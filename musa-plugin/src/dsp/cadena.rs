use std::collections::BTreeMap;

use musa_catalogo::{PedalId, ORDEN_CADENA};

use crate::afinador::Escucha;

use super::chorus::Chorus;
use super::compresor::Compresor;
use super::delay::Delay;
use super::doblador::Doblador;
use super::eq::Eq;
use super::flanger::Flanger;
use musa_catalogo::Gabinete as Modelo;

use super::gabinete::{Gabinete, MODELOS};
use super::octavador::Octavador;
use super::overdrive::Overdrive;
use super::phaser::Phaser;
use super::pulsos::{Oido, Pulsos};
use super::puerta::Puerta;
use super::reverb::Reverb;
use super::tremolo::Tremolo;
use super::{PasaTodo, Pedal, Rampa};

const FUNDIDO_MS: f32 = 20.0;
const MEMORIA_LADO_S: f32 = 0.3;
const ENERGIA_MINIMA_LADO: f32 = 1e-7;
const ENTRA_LADO: f32 = 10.0;
const SALE_LADO: f32 = 4.0;
const ENTRADA_MAXIMA: f32 = 16.0;
const TECHO: f32 = 0.95;
const SOSTEN_LIMITE_MS: f32 = 25.0;
const RELEASE_LIMITE_MS: f32 = 150.0;

struct Eslabon {
    pedal: Box<dyn Pedal>,
    mezcla: Rampa,
}

impl Eslabon {
    fn nuevo(pedal: Box<dyn Pedal>) -> Self {
        Self {
            pedal,
            mezcla: Rampa::nueva(FUNDIDO_MS),
        }
    }

    fn encender(&mut self, encendido: bool) {
        let apagado = self.mezcla.estable() && self.mezcla.actual() == 0.0;
        if encendido && apagado {
            self.pedal.reiniciar();
        }
        self.mezcla.objetivo(if encendido { 1.0 } else { 0.0 });
    }

    fn procesar(
        &mut self,
        seco_izq: &mut [f32],
        seco_der: &mut [f32],
        izq: &mut [f32],
        der: &mut [f32],
    ) {
        let mezcla = &mut self.mezcla;
        if mezcla.estable() && mezcla.actual() == 0.0 {
            return;
        }
        if mezcla.estable() && mezcla.actual() == 1.0 {
            self.pedal.procesar(izq, der);
            return;
        }
        seco_izq.copy_from_slice(izq);
        seco_der.copy_from_slice(der);
        self.pedal.procesar(izq, der);
        for i in 0..izq.len() {
            let m = mezcla.siguiente();
            izq[i] = seco_izq[i] + (izq[i] - seco_izq[i]) * m;
            der[i] = seco_der[i] + (der[i] - seco_der[i]) * m;
        }
    }
}

pub struct Cadena {
    eslabones: Vec<Eslabon>,
    gabinete: Eslabon,
    tipos_gabinete: [BTreeMap<String, f32>; MODELOS.len()],
    modelo: Modelo,
    seco_izq: Vec<f32>,
    seco_der: Vec<f32>,
    ganancia_entrada: Rampa,
    ganancia_salida: Rampa,
    compensacion: Compensacion,
    limitador: Limitador,
    lado: Lado,
    volumen: Rampa,
    oido: Oido,
}

const BAJADA_MS: f32 = 5.0;
const SUBIDA_MS: f32 = 40.0;
const RANGO_COMPENSACION_DB: f32 = 60.0;

struct Compensacion {
    actual_db: f32,
    objetivo_db: f32,
    paso_bajada: f32,
    paso_subida: f32,
    ganancia: f32,
}

impl Compensacion {
    fn nueva() -> Self {
        Self {
            actual_db: 0.0,
            objetivo_db: 0.0,
            paso_bajada: 1.0,
            paso_subida: 1.0,
            ganancia: 1.0,
        }
    }

    fn preparar(&mut self, fs: f32) {
        self.paso_bajada = RANGO_COMPENSACION_DB / (BAJADA_MS / 1000.0 * fs);
        self.paso_subida = RANGO_COMPENSACION_DB / (SUBIDA_MS / 1000.0 * fs);
        self.actual_db = self.objetivo_db;
        self.ganancia = super::db_a_ganancia(self.actual_db);
    }

    fn siguiente(&mut self) -> f32 {
        let diferencia = self.objetivo_db - self.actual_db;
        if diferencia < 0.0 {
            self.actual_db = (self.actual_db - self.paso_bajada).max(self.objetivo_db);
        } else if diferencia > 0.0 {
            self.actual_db = (self.actual_db + self.paso_subida).min(self.objetivo_db);
        } else {
            return self.ganancia;
        }
        self.ganancia = super::db_a_ganancia(self.actual_db);
        self.ganancia
    }
}

struct Lado {
    fs: f32,
    energias: [f32; 2],
    unico: Option<usize>,
    pesos: [Rampa; 2],
}

impl Lado {
    fn nuevo() -> Self {
        Self {
            fs: 48_000.0,
            energias: [0.0; 2],
            unico: None,
            pesos: [0.5, 0.5].map(|peso| {
                let mut rampa = Rampa::nueva(100.0);
                rampa.fijar(peso);
                rampa
            }),
        }
    }

    fn preparar(&mut self, fs: f32) {
        self.fs = fs;
        self.pesos.iter_mut().for_each(|p| p.preparar(fs));
    }

    fn escuchar(&mut self, izq: &[f32], der: &[f32]) {
        let n = izq.len().max(1) as f32;
        let coef = (-n / (MEMORIA_LADO_S * self.fs)).exp();
        for (energia, canal) in self.energias.iter_mut().zip([izq, der]) {
            let actual = canal.iter().map(|x| x * x).sum::<f32>() / n;
            *energia = actual + coef * (*energia - actual);
        }
        let fuerte = usize::from(self.energias[1] > self.energias[0]);
        let (mayor, menor) = (self.energias[fuerte], self.energias[1 - fuerte]);
        if mayor < ENERGIA_MINIMA_LADO {
            return;
        }
        if mayor > ENTRA_LADO * menor {
            self.unico = Some(fuerte);
        } else if mayor < SALE_LADO * menor {
            self.unico = None;
        }
        for (canal, peso) in self.pesos.iter_mut().enumerate() {
            peso.objetivo(match self.unico {
                None => 0.5,
                Some(u) if u == canal => 1.0,
                Some(_) => 0.0,
            });
        }
    }
}

struct Limitador {
    ganancia: f32,
    sosten: usize,
    sosten_total: usize,
    coef: f32,
}

impl Limitador {
    fn nuevo() -> Self {
        Self {
            ganancia: 1.0,
            sosten: 0,
            sosten_total: 0,
            coef: 1.0,
        }
    }

    fn preparar(&mut self, fs: f32) {
        self.sosten_total = (SOSTEN_LIMITE_MS / 1000.0 * fs) as usize;
        self.coef = 1.0 - (-1.0 / (RELEASE_LIMITE_MS / 1000.0 * fs)).exp();
        self.ganancia = 1.0;
    }

    fn siguiente(&mut self, pico: f32) -> f32 {
        let necesaria = TECHO / pico.max(TECHO);
        if necesaria <= self.ganancia {
            self.ganancia = necesaria;
            self.sosten = self.sosten_total;
        } else if self.sosten > 0 {
            self.sosten -= 1;
        } else {
            self.ganancia += (1.0 - self.ganancia) * self.coef;
            if self.ganancia > 0.9999 {
                self.ganancia = 1.0;
            }
            self.ganancia = self.ganancia.min(necesaria);
        }
        self.ganancia
    }
}

fn posicion(id: PedalId) -> usize {
    ORDEN_CADENA
        .iter()
        .position(|p| *p == id)
        .expect("todo PedalId está en ORDEN_CADENA")
}

impl Cadena {
    pub fn nueva() -> Self {
        Self {
            eslabones: ORDEN_CADENA
                .iter()
                .map(|_| Eslabon::nuevo(Box::new(PasaTodo)))
                .collect(),
            gabinete: Eslabon::nuevo(Box::new(Gabinete::default())),
            tipos_gabinete: std::array::from_fn(|t| BTreeMap::from([("tipo".to_string(), t as f32)])),
            modelo: Modelo::Guitarra,
            seco_izq: Vec::new(),
            seco_der: Vec::new(),
            ganancia_entrada: Self::rampa_unitaria(),
            ganancia_salida: Self::rampa_unitaria(),
            compensacion: Compensacion::nueva(),
            limitador: Limitador::nuevo(),
            lado: Lado::nuevo(),
            volumen: Self::rampa_unitaria(),
            oido: Oido::default(),
        }
    }

    fn rampa_unitaria() -> Rampa {
        let mut rampa = Rampa::nueva(30.0);
        rampa.fijar(1.0);
        rampa
    }

    pub fn completa() -> Self {
        let mut cadena = Self::nueva();
        cadena.poner(PedalId::Puerta, Box::new(Puerta::default()));
        cadena.poner(PedalId::Octavador, Box::new(Octavador::default()));
        cadena.poner(PedalId::Overdrive, Box::new(Overdrive::default()));
        cadena.poner(PedalId::Compresor, Box::new(Compresor::default()));
        cadena.poner(PedalId::Eq, Box::new(Eq::default()));
        cadena.poner(PedalId::Chorus, Box::new(Chorus::default()));
        cadena.poner(PedalId::Flanger, Box::new(Flanger::default()));
        cadena.poner(PedalId::Phaser, Box::new(Phaser::default()));
        cadena.poner(PedalId::Tremolo, Box::new(Tremolo::default()));
        cadena.poner(PedalId::Doblador, Box::new(Doblador::default()));
        cadena.poner(PedalId::Delay, Box::new(Delay::default()));
        cadena.poner(PedalId::Reverb, Box::new(Reverb::default()));
        cadena.fijar_gabinete(true);
        cadena.gabinete.mezcla.saltar();
        cadena
    }

    pub fn poner(&mut self, id: PedalId, pedal: Box<dyn Pedal>) {
        self.eslabones[posicion(id)].pedal = pedal;
    }

    pub fn preparar(&mut self, frecuencia: f32, max_bloque: usize) {
        self.seco_izq = vec![0.0; max_bloque];
        self.seco_der = vec![0.0; max_bloque];
        self.ganancia_entrada.preparar(frecuencia);
        self.ganancia_entrada.saltar();
        self.ganancia_salida.preparar(frecuencia);
        self.ganancia_salida.saltar();
        self.compensacion.preparar(frecuencia);
        self.limitador.preparar(frecuencia);
        self.lado.preparar(frecuencia);
        self.volumen.preparar(frecuencia);
        self.oido.preparar(frecuencia);
        for eslabon in self.eslabones.iter_mut().chain([&mut self.gabinete]) {
            eslabon.pedal.preparar(frecuencia, max_bloque);
            eslabon.mezcla.preparar(frecuencia);
        }
    }

    pub fn fijar_gabinete(&mut self, encendido: bool) {
        self.gabinete.encender(encendido);
    }

    pub fn fijar_modelo(&mut self, modelo: Modelo) {
        self.fijar_gabinete(modelo != Modelo::Apagado);
        if let Some(cual) = MODELOS.iter().position(|m| *m == modelo && modelo != self.modelo) {
            self.modelo = modelo;
            self.gabinete.pedal.aplicar(&self.tipos_gabinete[cual]);
        }
    }

    pub fn fijar_compensacion_db(&mut self, db: f32) {
        self.compensacion.objetivo_db = db;
    }

    pub fn publicar(&self, pulsos: &Pulsos) {
        self.oido.publicar(pulsos);
        for (k, eslabon) in self.eslabones.iter().enumerate() {
            let quieto = eslabon.mezcla.estable() && eslabon.mezcla.actual() == 0.0;
            pulsos.publicar_pedal(k, if quieto { [0.0; 3] } else { eslabon.pedal.pulso() });
        }
    }

    pub fn fijar_silencio(&mut self, silencio: bool) {
        self.volumen.objetivo(if silencio { 0.0 } else { 1.0 });
    }

    pub fn fijar_salida_db(&mut self, db: f32) {
        let mudo = db <= crate::params::SALIDA_MINIMA_DB;
        self.ganancia_salida.objetivo(if mudo { 0.0 } else { super::db_a_ganancia(db) });
    }

    pub fn fijar_entrada_db(&mut self, db: f32) {
        self.ganancia_entrada.objetivo(super::db_a_ganancia(db));
    }

    pub fn encender(&mut self, id: PedalId, encendido: bool) {
        self.eslabones[posicion(id)].encender(encendido);
    }

    pub fn encendido(&self, id: PedalId) -> bool {
        let mezcla = &self.eslabones[posicion(id)].mezcla;
        !(mezcla.estable() && mezcla.actual() == 0.0)
    }

    pub fn aplicar(&mut self, id: PedalId, valores: &BTreeMap<String, f32>) {
        self.eslabones[posicion(id)].pedal.aplicar(valores);
    }

    pub fn reiniciar(&mut self) {
        for eslabon in self.eslabones.iter_mut().chain([&mut self.gabinete]) {
            eslabon.pedal.reiniciar();
        }
        self.limitador.ganancia = 1.0;
        self.limitador.sosten = 0;
        self.lado.energias = [0.0; 2];
    }

    pub fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        self.procesar_con(izq, der, None);
    }

    pub fn procesar_con(&mut self, izq: &mut [f32], der: &mut [f32], escucha: Option<&Escucha>) {
        for x in izq.iter_mut().chain(der.iter_mut()) {
            *x = if x.is_finite() { x.clamp(-ENTRADA_MAXIMA, ENTRADA_MAXIMA) } else { 0.0 };
        }
        let n = izq.len().min(der.len());
        for inicio in (0..n).step_by(self.seco_izq.len().max(1)) {
            let fin = (inicio + self.seco_izq.len().max(1)).min(n);
            self.procesar_bloque(&mut izq[inicio..fin], &mut der[inicio..fin], escucha);
        }
    }

    fn salida(&mut self, izq: &mut [f32], der: &mut [f32]) {
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let g = self.compensacion.siguiente() * self.ganancia_salida.siguiente();
            let [x, y] = [*l * g, *r * g].map(|m| if m.is_finite() { m } else { 0.0 });
            let limite = self.limitador.siguiente(x.abs().max(y.abs()));
            let volumen = self.volumen.siguiente();
            *l = x * limite * volumen;
            *r = y * limite * volumen;
        }
    }

    fn procesar_bloque(&mut self, izq: &mut [f32], der: &mut [f32], escucha: Option<&Escucha>) {
        let n = izq.len();
        self.lado.escuchar(izq, der);
        for i in 0..n {
            let g = self.ganancia_entrada.siguiente();
            let [peso_izq, peso_der] = &mut self.lado.pesos;
            let limpia = izq[i] * peso_izq.siguiente() + der[i] * peso_der.siguiente();
            if let Some(e) = escucha {
                e.escribir(limpia);
            }
            let mono = limpia * g;
            izq[i] = mono;
            der[i] = mono;
        }
        self.oido.escuchar(izq);
        let (seco_izq, seco_der) = (&mut self.seco_izq[..n], &mut self.seco_der[..n]);
        let tras_eq = posicion(PedalId::Eq);
        for (k, eslabon) in self.eslabones.iter_mut().enumerate() {
            eslabon.procesar(seco_izq, seco_der, izq, der);
            if k == tras_eq {
                self.gabinete.procesar(seco_izq, seco_der, izq, der);
            }
        }
        self.salida(izq, der);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::{energia, salto_maximo, seno};

    const FS: f32 = 48_000.0;
    const BLOQUE: usize = 64;

    struct Invertir;

    impl Pedal for Invertir {
        fn preparar(&mut self, _frecuencia: f32, _max_bloque: usize) {}
        fn reiniciar(&mut self) {}
        fn aplicar(&mut self, _valores: &BTreeMap<String, f32>) {}
        fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
            izq.iter_mut().chain(der.iter_mut()).for_each(|x| *x = -*x);
        }
    }

    fn procesar_por_bloques(
        cadena: &mut Cadena,
        izq: &mut [f32],
        der: &mut [f32],
        al_bloque: impl Fn(usize, &mut Cadena),
    ) {
        for (n, (i, d)) in izq
            .chunks_mut(BLOQUE)
            .zip(der.chunks_mut(BLOQUE))
            .enumerate()
        {
            al_bloque(n, cadena);
            cadena.procesar(i, d);
        }
    }

    #[test]
    fn todo_apagado_es_identidad() {
        let original = seno(440.0, 0.5, 4800, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        let mut cadena = Cadena::nueva();
        cadena.poner(PedalId::Chorus, Box::new(Invertir));
        cadena.preparar(FS, BLOQUE);
        procesar_por_bloques(&mut cadena, &mut izq, &mut der, |_, _| {});
        for (a, b) in izq.iter().zip(&original) {
            assert!((a - b).abs() < 1e-6);
        }
        assert_eq!(izq, der);
    }

    #[test]
    fn un_pedal_descompuesto_no_llega_a_la_salida() {
        struct Roto;
        impl Pedal for Roto {
            fn preparar(&mut self, _frecuencia: f32, _max_bloque: usize) {}
            fn reiniciar(&mut self) {}
            fn aplicar(&mut self, _valores: &BTreeMap<String, f32>) {}
            fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
                izq.fill(f32::NAN);
                der.fill(f32::INFINITY);
            }
        }
        let mut cadena = Cadena::nueva();
        cadena.poner(PedalId::Chorus, Box::new(Roto));
        cadena.preparar(FS, BLOQUE);
        cadena.encender(PedalId::Chorus, true);
        let (mut izq, mut der) = (vec![0.1; 4800], vec![0.1; 4800]);
        procesar_por_bloques(&mut cadena, &mut izq, &mut der, |_, _| {});
        assert!(izq.iter().chain(&der).all(|x| x.is_finite() && x.abs() <= TECHO));
        cadena.encender(PedalId::Chorus, false);
        let (mut izq, mut der) = (vec![0.1; 4800], vec![0.1; 4800]);
        procesar_por_bloques(&mut cadena, &mut izq, &mut der, |_, _| {});
        assert!((izq[4799] - 0.1).abs() < 1e-3);
    }

    #[test]
    fn encender_no_produce_clicks() {
        let original = seno(440.0, 0.5, 96_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        let mut cadena = Cadena::nueva();
        cadena.poner(PedalId::Delay, Box::new(Invertir));
        cadena.preparar(FS, BLOQUE);
        procesar_por_bloques(&mut cadena, &mut izq, &mut der, |n, c| {
            if n == 37 {
                c.encender(PedalId::Delay, true);
            }
        });
        assert!(salto_maximo(&izq) < 0.05, "salto de {}", salto_maximo(&izq));
        let ultimo = original.len() - 1;
        assert!(
            (izq[ultimo] + original[ultimo]).abs() < 0.05 * original[ultimo].abs().max(0.01),
            "al final el pedal debe estar encendido"
        );
    }

    #[test]
    fn alternar_gabinete_no_produce_clicks() {
        let original = seno(440.0, 0.5, 96_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        let mut cadena = Cadena::completa();
        cadena.preparar(FS, BLOQUE);
        procesar_por_bloques(&mut cadena, &mut izq, &mut der, |n, c| {
            if n == 300 {
                c.fijar_gabinete(false);
            }
            if n == 900 {
                c.fijar_gabinete(true);
            }
        });
        assert!(
            salto_maximo(&izq[4_800..]) < 0.08,
            "salto de {}",
            salto_maximo(&izq[4_800..])
        );
    }

    #[test]
    fn el_gabinete_de_bajo_deja_pasar_el_mi_grave() {
        let medir = |bajo: bool| {
            let mut cadena = Cadena::completa();
            cadena.preparar(FS, BLOQUE);
            cadena.fijar_modelo(if bajo { Modelo::Bajo } else { Modelo::Guitarra });
            cadena.reiniciar();
            let mut izq = seno(41.2, 0.3, 48_000, FS);
            let mut der = izq.clone();
            procesar_por_bloques(&mut cadena, &mut izq, &mut der, |_, _| {});
            energia(&izq[24_000..])
        };
        assert!(medir(true) > 3.0 * medir(false));
    }

    #[test]
    fn apagar_no_produce_clicks() {
        let original = seno(440.0, 0.5, 96_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        let mut cadena = Cadena::nueva();
        cadena.poner(PedalId::Reverb, Box::new(Invertir));
        cadena.preparar(FS, BLOQUE);
        cadena.encender(PedalId::Reverb, true);
        procesar_por_bloques(&mut cadena, &mut izq, &mut der, |n, c| {
            if n == 41 {
                c.encender(PedalId::Reverb, false);
            }
        });
        assert!(salto_maximo(&der[960..]) < 0.05);
        let ultimo = original.len() - 1;
        assert!((der[ultimo] - original[ultimo]).abs() < 0.05 * original[ultimo].abs().max(0.01));
    }

    #[test]
    #[ignore]
    fn cadena_completa_rendimiento() {
        use crate::dsp::pruebas::ruido;
        let mut cadena = Cadena::completa();
        cadena.preparar(FS, 512);
        for id in ORDEN_CADENA {
            cadena.encender(id, true);
        }
        let mut izq = ruido(480_000, 1);
        let mut der = ruido(480_000, 2);
        let inicio = std::time::Instant::now();
        for (i, d) in izq.chunks_mut(512).zip(der.chunks_mut(512)) {
            cadena.procesar(i, d);
        }
        let duracion = inicio.elapsed();
        println!("10 s de audio en {duracion:?}");
        assert!(duracion.as_secs_f32() < 1.5);
        assert!(izq.iter().all(|x| x.is_finite()));
    }

    #[test]
    #[ignore]
    fn cadena_pesada_rendimiento() {
        use crate::dsp::pruebas::ruido;
        let mut cadena = Cadena::completa();
        cadena.preparar(FS, 512);
        for id in ORDEN_CADENA {
            cadena.encender(id, true);
        }
        cadena.aplicar(PedalId::Delay, &[("tipo".to_string(), 1.0)].into_iter().collect());
        cadena.aplicar(PedalId::Reverb, &[("tipo".to_string(), 3.0)].into_iter().collect());
        let mut izq = ruido(480_000, 1);
        let mut der = ruido(480_000, 2);
        let inicio = std::time::Instant::now();
        for (i, d) in izq.chunks_mut(512).zip(der.chunks_mut(512)) {
            cadena.procesar(i, d);
        }
        let duracion = inicio.elapsed();
        println!("10 s de audio pesado en {duracion:?}");
        assert!(duracion.as_secs_f32() < 1.5);
        assert!(izq.iter().all(|x| x.is_finite()));
    }

    fn rasgueos(nivel_db: f32, segundos: usize) -> Vec<f32> {
        (0..(FS as usize * segundos))
            .map(|i| {
                let t = i as f32 / FS;
                let decae = (-4.0 * (t % 1.0)).exp() * 10f32.powf(nivel_db / 20.0);
                decae
                    * [196.0f32, 246.9, 293.7]
                        .iter()
                        .map(|f| (std::f32::consts::TAU * f * t).sin())
                        .sum::<f32>()
                    / 3.0
            })
            .collect()
    }

    fn rms_db(s: &[f32]) -> f32 {
        10.0 * (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).log10()
    }

    fn pasar(cadena: &mut Cadena, senal: &[f32]) -> Vec<f32> {
        let (mut izq, mut der) = (senal.to_vec(), senal.to_vec());
        for (a, b) in izq.chunks_mut(512).zip(der.chunks_mut(512)) {
            cadena.procesar(a, b);
        }
        izq
    }

    fn cadena_con(pedales: &[(PedalId, &[(&str, f32)])]) -> Cadena {
        let mut cadena = Cadena::completa();
        cadena.preparar(FS, 512);
        for (id, pares) in pedales {
            cadena.aplicar(
                *id,
                &pares.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            );
            cadena.encender(*id, true);
        }
        cadena
    }

    #[test]
    fn nunca_satura() {
        let mut cadena = cadena_con(&[(
            PedalId::Compresor,
            &[("umbral_db", -40.0), ("ratio", 8.0), ("ganancia_db", 24.0)],
        )]);
        let salida = pasar(&mut cadena, &rasgueos(-1.0, 3));
        assert!(
            salida.iter().all(|x| x.abs() <= 1.0),
            "pico {}",
            crate::dsp::pruebas::pico(&salida)
        );
    }

    #[test]
    fn ganancia_de_entrada_sube_antes_de_la_puerta() {
        let entrada = rasgueos(-48.0, 4);
        let medir = |db: f32| {
            let mut cadena = cadena_con(&[(
                PedalId::Puerta,
                &[("umbral_db", -50.0), ("release_ms", 150.0)],
            )]);
            cadena.fijar_entrada_db(db);
            let salida = pasar(&mut cadena, &entrada);
            rms_db(&salida[FS as usize * 2..])
        };
        let sin = medir(0.0);
        let con = medir(30.0);
        assert!(
            sin < rms_db(&entrada[FS as usize * 2..]) - 10.0,
            "sin ganancia la puerta debería cortar ({sin} dB)"
        );
        let esperado = rms_db(&entrada[FS as usize * 2..]) + 30.0;
        assert!(
            (con - esperado).abs() < 2.0,
            "con +30 dB sale {con} dB, se esperaba {esperado}"
        );
    }

    #[test]
    fn guitarra_en_un_canal_queda_al_centro() {
        let mut cadena = Cadena::completa();
        cadena.preparar(FS, 512);
        let mut izq = seno(220.0, 0.3, 9600, FS);
        let mut der = vec![0.0; 9600];
        for (a, b) in izq.chunks_mut(512).zip(der.chunks_mut(512)) {
            cadena.procesar(a, b);
        }
        let (l, r) = (rms_db(&izq[4800..]), rms_db(&der[4800..]));
        assert!((l - r).abs() < 0.5, "izquierda {l} dB, derecha {r} dB");
    }

    #[test]
    fn primera_nota_tras_silencio_no_da_golpe() {
        let mut cadena = cadena_con(&[(
            PedalId::Puerta,
            &[("umbral_db", -50.0), ("release_ms", 150.0)],
        )]);
        let escala = 10f32.powf(-57.0 / 20.0);
        let fuentes: Vec<Vec<f32>> = (0..12)
            .map(|k| crate::dsp::pruebas::ruido(FS as usize * 2, 200 + k))
            .collect();
        let mut senal: Vec<f32> = (0..FS as usize * 2)
            .map(|i| escala * fuentes.iter().map(|f| f[i]).sum::<f32>() / 2.0)
            .collect();
        let inicio_nota = senal.len();
        senal.extend(rasgueos(-20.0, 2));
        let salida = pasar(&mut cadena, &senal);
        let ventana = inicio_nota..inicio_nota + 4_800;
        let golpe_db = 20.0
            * (crate::dsp::pruebas::pico(&salida[ventana.clone()])
                / crate::dsp::pruebas::pico(&senal[ventana]))
            .log10();
        assert!(
            golpe_db < 2.0,
            "la primera nota sale {golpe_db} dB más fuerte"
        );
    }

    #[test]
    fn el_limite_final_no_ensucia_un_tono_limpio() {
        for amplitud in [1.4, 2.0, 4.0] {
            let mut cadena = Cadena::completa();
            cadena.preparar(FS, 512);
            cadena.fijar_gabinete(false);
            let salida = pasar(&mut cadena, &seno(220.0, amplitud, 96_000, FS));
            assert!(crate::dsp::pruebas::pico(&salida) <= 1.0);
            let cola = &salida[48_000..];
            let magnitud = |f: f32| {
                let (re, im) = cola.iter().enumerate().fold((0.0f64, 0.0f64), |(re, im), (n, x)| {
                    let w = std::f64::consts::TAU * f64::from(f) * n as f64 / f64::from(FS);
                    (re + f64::from(*x) * w.cos(), im + f64::from(*x) * w.sin())
                });
                re.hypot(im)
            };
            let armonicos = (2..=7).map(|k| magnitud(220.0 * k as f32).powi(2)).sum::<f64>().sqrt();
            let thd = 100.0 * armonicos / magnitud(220.0);
            assert!(thd < 1.0, "amplitud {amplitud}: distorsión {thd:.2} %");
        }
    }

    #[test]
    fn un_cable_mono_no_pierde_volumen() {
        let guitarra = seno(220.0, 0.2, 96_000, FS);
        let reflejo: Vec<f32> = guitarra.iter().map(|x| 0.18 * x).collect();
        let medir = |izq: &[f32], der: &[f32]| {
            let mut cadena = Cadena::completa();
            cadena.preparar(FS, 512);
            let (mut l, mut r) = (izq.to_vec(), der.to_vec());
            for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                cadena.procesar(a, b);
            }
            (rms_db(&l[48_000..]), salto_maximo(&l))
        };
        let (parejo, salto) = medir(&guitarra, &guitarra);
        for (izq, der) in [(&reflejo, &guitarra), (&guitarra, &reflejo)] {
            let (nivel, brinco) = medir(izq, der);
            assert!((nivel - parejo).abs() < 0.1, "{nivel} dB contra {parejo} dB");
            assert!(brinco < 1.1 * salto);
        }
    }

    #[test]
    fn afinar_en_silencio_calla_pero_escucha() {
        let escucha = Escucha::default();
        let mut cadena = Cadena::completa();
        cadena.preparar(FS, 512);
        cadena.fijar_silencio(true);
        let (mut izq, mut der) = (seno(110.0, 0.1, 48_000, FS), seno(110.0, 0.1, 48_000, FS));
        for (a, b) in izq.chunks_mut(256).zip(der.chunks_mut(256)) {
            cadena.procesar_con(a, b, Some(&escucha));
        }
        assert!(izq[4_800..].iter().all(|x| *x == 0.0));
        let hz = crate::afinador::detectar(&escucha.ultimas(FS), FS).unwrap();
        assert!((hz - 110.0).abs() < 0.1, "{hz}");
    }

    #[test]
    fn los_pulsos_cuentan_lo_que_hace_cada_pedal() {
        let mut cadena = cadena_con(&[
            (PedalId::Puerta, &[("umbral_db", -50.0)]),
            (PedalId::Compresor, &[("umbral_db", -30.0), ("ratio", 8.0)]),
            (PedalId::Overdrive, &[("ganancia_db", 30.0)]),
            (PedalId::Delay, &[("tiempo_ms", 200.0), ("mezcla", 0.5)]),
            (PedalId::Reverb, &[("mezcla", 0.5)]),
        ]);
        let pulsos = Pulsos::default();
        let leer = |id: PedalId| pulsos.pedal(posicion(id));
        pasar(&mut cadena, &vec![0.0; 48_000]);
        cadena.publicar(&pulsos);
        assert!(leer(PedalId::Puerta)[0] < 0.01);
        assert_eq!((leer(PedalId::Overdrive)[0], leer(PedalId::Compresor)[0]), (0.0, 0.0));
        pasar(&mut cadena, &seno(196.0, 0.4, 48_000, FS));
        cadena.publicar(&pulsos);
        assert!(leer(PedalId::Puerta)[0] > 0.9);
        assert!(leer(PedalId::Overdrive)[0] > 0.7);
        assert!(leer(PedalId::Compresor)[0] > 3.0);
        assert!(leer(PedalId::Delay)[0] > 0.05 && (leer(PedalId::Delay)[1] - 0.2).abs() < 1e-3);
        assert!(leer(PedalId::Reverb)[0] > 0.01);
        assert_eq!(leer(PedalId::Chorus), [0.0; 3]);
        assert!(pulsos.nivel() > 0.3);
    }

    #[test]
    fn la_salida_sube_baja_y_calla_sin_tronar() {
        let nivel = |db: f32, amplitud: f32| {
            let mut cadena = cadena_con(&[]);
            cadena.fijar_salida_db(db);
            let salida = pasar(&mut cadena, &seno(196.0, amplitud, 48_000, FS));
            assert!(salida.iter().all(|x| x.abs() <= TECHO + 1e-4));
            rms_db(&salida[24_000..])
        };
        let normal = nivel(0.0, 0.2);
        assert!((nivel(-12.0, 0.2) - normal + 12.0).abs() < 0.1);
        assert!((nivel(6.0, 0.2) - normal - 6.0).abs() < 0.1);
        assert!(nivel(-40.0, 0.2) < -90.0);
        nivel(6.0, 0.9);
    }

    #[test]
    fn un_dato_corrupto_no_mata_el_sonido() {
        let tocar = |malo: Option<f32>| {
            let mut cadena = cadena_con(&[]);
            for id in ORDEN_CADENA {
                cadena.aplicar(id, &BTreeMap::new());
                cadena.encender(id, true);
            }
            let mut senal = seno(196.0, 0.3, 96_000, FS);
            if let Some(malo) = malo {
                senal[5_000] = malo;
            }
            let salida = pasar(&mut cadena, &senal);
            assert!(salida.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{malo:?}");
            rms_db(&salida[72_000..])
        };
        let sana = tocar(None);
        assert!(sana > -40.0);
        for malo in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30] {
            let nivel = tocar(Some(malo));
            assert!((nivel - sana).abs() < 3.0, "{malo}: {nivel} dB contra {sana} dB");
        }
    }

    #[test]
    fn reiniciar_deja_cambiar_de_lado() {
        let mut cadena = Cadena::completa();
        cadena.preparar(48_000.0, 512);
        let nota = seno(220.0, 0.2, 48_000, 48_000.0);
        cadena.procesar(&mut nota.clone(), &mut vec![0.0; 48_000]);
        cadena.reiniciar();
        let mut izq = vec![0.0; 24_000];
        let mut der: Vec<f32> = nota[..24_000].iter().map(|x| x * 0.05).collect();
        cadena.procesar(&mut izq, &mut der);
        assert!(izq[12_000..].iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.005);
    }

    #[test]
    fn el_volumen_mudo_no_deja_pasar_el_inicio() {
        let mut cadena = Cadena::completa();
        cadena.fijar_salida_db(-40.0);
        cadena.preparar(48_000.0, 512);
        let mut izq = seno(220.0, 0.2, 4_800, 48_000.0);
        let mut der = izq.clone();
        cadena.procesar(&mut izq, &mut der);
        assert!(izq.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn reiniciar_olvida_el_limitador() {
        let nota = crate::dsp::pruebas::cuerda(110.0, 0.5, 0.0, 960, 48_000.0);
        let medir = |previo: f32| {
            let mut cadena = Cadena::completa();
            cadena.preparar(48_000.0, 512);
            cadena.fijar_salida_db(6.0);
            let mut ruido: Vec<f32> = crate::dsp::pruebas::cuerda(110.0, 0.5, 0.0, 14_400, 48_000.0).iter().map(|x| x * previo).collect();
            let mut otro = ruido.clone();
            cadena.procesar(&mut ruido, &mut otro);
            cadena.reiniciar();
            let mut a: Vec<f32> = nota.iter().map(|x| x * 0.05).collect();
            let mut b = a.clone();
            cadena.procesar(&mut a, &mut b);
            a.iter().map(|x| x * x).sum::<f32>()
        };
        let db: f32 = 10.0 * (medir(8.0) / medir(0.0)).log10();
        assert!(db.abs() < 1.0, "{db:.1} dB");
    }
}
