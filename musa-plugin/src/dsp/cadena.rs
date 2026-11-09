use std::collections::BTreeMap;

use musa_catalogo::{PedalId, ORDEN_CADENA};

use super::chorus::Chorus;
use super::compresor::Compresor;
use super::delay::Delay;
use super::eq::Eq;
use super::gabinete::Gabinete;
use super::overdrive::Overdrive;
use super::phaser::Phaser;
use super::puerta::Puerta;
use super::reverb::Reverb;
use super::tremolo::Tremolo;
use super::{PasaTodo, Pedal, Rampa};

const FUNDIDO_MS: f32 = 20.0;
const INICIO_LIMITE: f32 = 0.9;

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
    seco_izq: Vec<f32>,
    seco_der: Vec<f32>,
    ganancia_entrada: Rampa,
    compensacion: Compensacion,
}

const BAJADA_MS: f32 = 5.0;
const SUBIDA_MS: f32 = 40.0;
const RANGO_COMPENSACION_DB: f32 = 60.0;

struct Compensacion {
    actual_db: f32,
    objetivo_db: f32,
    paso_bajada: f32,
    paso_subida: f32,
}

impl Compensacion {
    fn nueva() -> Self {
        Self {
            actual_db: 0.0,
            objetivo_db: 0.0,
            paso_bajada: 1.0,
            paso_subida: 1.0,
        }
    }

    fn preparar(&mut self, fs: f32) {
        self.paso_bajada = RANGO_COMPENSACION_DB / (BAJADA_MS / 1000.0 * fs);
        self.paso_subida = RANGO_COMPENSACION_DB / (SUBIDA_MS / 1000.0 * fs);
        self.actual_db = self.objetivo_db;
    }

    fn siguiente(&mut self) -> f32 {
        let diferencia = self.objetivo_db - self.actual_db;
        if diferencia < 0.0 {
            self.actual_db = (self.actual_db - self.paso_bajada).max(self.objetivo_db);
        } else if diferencia > 0.0 {
            self.actual_db = (self.actual_db + self.paso_subida).min(self.objetivo_db);
        }
        super::db_a_ganancia(self.actual_db)
    }
}

fn limitar(x: f32) -> f32 {
    let magnitud = x.abs();
    if magnitud <= INICIO_LIMITE {
        return x;
    }
    let margen = 1.0 - INICIO_LIMITE;
    x.signum() * (INICIO_LIMITE + margen * ((magnitud - INICIO_LIMITE) / margen).tanh())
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
            seco_izq: Vec::new(),
            seco_der: Vec::new(),
            ganancia_entrada: Self::rampa_unitaria(),
            compensacion: Compensacion::nueva(),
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
        cadena.poner(PedalId::Overdrive, Box::new(Overdrive::default()));
        cadena.poner(PedalId::Compresor, Box::new(Compresor::default()));
        cadena.poner(PedalId::Eq, Box::new(Eq::default()));
        cadena.poner(PedalId::Chorus, Box::new(Chorus::default()));
        cadena.poner(PedalId::Phaser, Box::new(Phaser::default()));
        cadena.poner(PedalId::Tremolo, Box::new(Tremolo::default()));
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
        self.compensacion.preparar(frecuencia);
        for eslabon in self.eslabones.iter_mut().chain([&mut self.gabinete]) {
            eslabon.pedal.preparar(frecuencia, max_bloque);
            eslabon.mezcla.preparar(frecuencia);
        }
    }

    pub fn fijar_gabinete(&mut self, encendido: bool) {
        self.gabinete.encender(encendido);
    }

    pub fn fijar_compensacion_db(&mut self, db: f32) {
        self.compensacion.objetivo_db = db;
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
    }

    pub fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let n = izq.len().min(der.len());
        for inicio in (0..n).step_by(self.seco_izq.len().max(1)) {
            let fin = (inicio + self.seco_izq.len().max(1)).min(n);
            self.procesar_bloque(&mut izq[inicio..fin], &mut der[inicio..fin]);
        }
    }

    fn salida(&mut self, izq: &mut [f32], der: &mut [f32]) {
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let g = self.compensacion.siguiente();
            *l = limitar(*l * g);
            *r = limitar(*r * g);
        }
    }

    fn procesar_bloque(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let n = izq.len();
        for i in 0..n {
            let g = self.ganancia_entrada.siguiente();
            let mono = 0.5 * (izq[i] + der[i]) * g;
            izq[i] = mono;
            der[i] = mono;
        }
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
    use crate::dsp::pruebas::{salto_maximo, seno};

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
}
