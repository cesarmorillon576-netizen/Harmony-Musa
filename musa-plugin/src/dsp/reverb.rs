use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use super::biquad::{Biquad, Forma};
use super::chorus::leer_interpolado;
use super::granos::{Cabeza, Granos};
use super::{avanzar, valor, Pedal, Rampa};

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS: [usize; 4] = [556, 441, 341, 225];
const DESFASE_ESTEREO: usize = 23;
const GANANCIA_ENTRADA: f32 = 0.015;
const ESCALA_MOJADO: f32 = 2.0;
const REALIMENTACION_REFERENCIA: f32 = 0.825;
const FS_PLACA: f32 = 29_761.0;
const DIFUSORES_PLACA: [(usize, f32); 4] = [(142, 0.75), (107, 0.75), (379, 0.625), (277, 0.625)];
const TANQUE: [[usize; 4]; 2] = [[672, 4453, 1800, 3720], [908, 4217, 2656, 3163]];
const SALIDAS_PLACA: [[(usize, usize, f32); 4]; 2] = [
    [(0, 266, 1.0), (0, 2974, 1.0), (2, 1990, -1.0), (1, 1996, 1.0)],
    [(2, 353, 1.0), (2, 3627, 1.0), (0, 2111, -1.0), (3, 335, 1.0)],
];
const ETAPAS_RESORTE: usize = 40;
const COEF_RESORTE: f32 = -0.6;
const LAZO_RESORTE_MS: [f32; 2] = [35.0, 41.0];
const OCTAVA: f32 = 2.0;
const CHORUS_MS: f32 = 4.0;
const CHORUS_HZ: f32 = 0.4;

#[derive(Default)]
struct Comb {
    buffer: Vec<f32>,
    indice: usize,
    filtro: f32,
}

impl Comb {
    fn procesar(&mut self, x: f32, realimentacion: f32, amortiguacion: f32) -> f32 {
        let salida = self.buffer[self.indice];
        self.filtro = salida * (1.0 - amortiguacion) + self.filtro * amortiguacion;
        self.buffer[self.indice] = x + self.filtro * realimentacion;
        self.indice = avanzar(self.indice, self.buffer.len());
        salida
    }
}

#[derive(Default)]
struct Difusor {
    buffer: Vec<f32>,
    indice: usize,
}

impl Difusor {
    fn procesar(&mut self, x: f32) -> f32 {
        let guardado = self.buffer[self.indice];
        let salida = guardado - x;
        self.buffer[self.indice] = x + guardado * 0.5;
        self.indice = avanzar(self.indice, self.buffer.len());
        salida
    }
}

#[derive(Default)]
struct Linea {
    buffer: Vec<f32>,
    indice: usize,
}

impl Linea {
    fn nueva(largo: usize) -> Self {
        Self { buffer: vec![0.0; largo.max(1)], indice: 0 }
    }

    fn leer(&self, retardo: usize) -> f32 {
        let largo = self.buffer.len();
        let retardo = retardo.min(largo - 1);
        self.buffer[if self.indice >= retardo { self.indice - retardo } else { self.indice + largo - retardo }]
    }

    fn salida(&self) -> f32 {
        self.buffer[avanzar(self.indice, self.buffer.len())]
    }

    fn escribir(&mut self, x: f32) {
        self.indice = avanzar(self.indice, self.buffer.len());
        self.buffer[self.indice] = x;
    }

    fn limpiar(&mut self) {
        self.buffer.fill(0.0);
    }
}

#[derive(Default)]
struct PasaTodo {
    linea: Linea,
    ganancia: f32,
}

impl PasaTodo {
    fn nuevo(largo: usize, ganancia: f32) -> Self {
        Self { linea: Linea::nueva(largo), ganancia }
    }

    fn procesar(&mut self, x: f32) -> f32 {
        let retrasado = self.linea.salida();
        let v = x - self.ganancia * retrasado;
        self.linea.escribir(v);
        retrasado + self.ganancia * v
    }
}

#[derive(Default)]
struct Sala {
    combs: [Vec<Comb>; 2],
    difusores: [Vec<Difusor>; 2],
}

impl Sala {
    fn preparar(&mut self, frecuencia: f32) {
        let escala = frecuencia / 44_100.0;
        let largo = |base: usize, canal: usize| {
            (((base + canal * DESFASE_ESTEREO) as f32 * escala) as usize).max(1)
        };
        for canal in 0..2 {
            self.combs[canal] = COMBS
                .iter()
                .map(|&b| Comb { buffer: vec![0.0; largo(b, canal)], ..Comb::default() })
                .collect();
            self.difusores[canal] = ALLPASS
                .iter()
                .map(|&b| Difusor { buffer: vec![0.0; largo(b, canal)], ..Difusor::default() })
                .collect();
        }
    }

    fn limpiar(&mut self) {
        for comb in self.combs.iter_mut().flatten() {
            comb.buffer.fill(0.0);
            comb.filtro = 0.0;
        }
        for difusor in self.difusores.iter_mut().flatten() {
            difusor.buffer.fill(0.0);
        }
    }

    fn procesar(&mut self, entrada: f32, tamano: f32, amortiguacion: f32) -> [f32; 2] {
        let realimentacion = 0.7 + 0.25 * tamano;
        let amortiguacion = 0.4 * amortiguacion;
        let compensacion = ((1.0 - realimentacion * realimentacion)
            / (1.0 - REALIMENTACION_REFERENCIA * REALIMENTACION_REFERENCIA))
            .sqrt();
        let mut salida = [0.0; 2];
        for (canal, s_canal) in salida.iter_mut().enumerate() {
            let mut s: f32 = self.combs[canal]
                .iter_mut()
                .map(|c| c.procesar(entrada * GANANCIA_ENTRADA, realimentacion, amortiguacion))
                .sum();
            for difusor in self.difusores[canal].iter_mut() {
                s = difusor.procesar(s);
            }
            *s_canal = s * ESCALA_MOJADO * compensacion;
        }
        salida
    }
}

#[derive(Default)]
struct Placa {
    difusores: Vec<PasaTodo>,
    tanque: [[PasaTodo; 2]; 2],
    lineas: [[Linea; 2]; 2],
    filtros: [f32; 2],
    fase: f32,
    fs: f32,
    modular: bool,
    escala: f32,
}

impl Placa {
    fn preparar(&mut self, frecuencia: f32, modular: bool) {
        let escala = frecuencia / FS_PLACA;
        let n = |b: usize| ((b as f32 * escala) as usize).max(1);
        self.escala = escala;
        self.fs = frecuencia;
        self.modular = modular;
        self.difusores = DIFUSORES_PLACA.iter().map(|&(b, g)| PasaTodo::nuevo(n(b), g)).collect();
        for (mitad, largos) in TANQUE.iter().enumerate() {
            self.tanque[mitad] = [PasaTodo::nuevo(n(largos[0]) + 32, -0.7), PasaTodo::nuevo(n(largos[2]), 0.5)];
            self.lineas[mitad] = [Linea::nueva(n(largos[1])), Linea::nueva(n(largos[3]))];
        }
    }

    fn limpiar(&mut self) {
        self.difusores.iter_mut().for_each(|d| d.linea.limpiar());
        for mitad in 0..2 {
            self.tanque[mitad].iter_mut().for_each(|d| d.linea.limpiar());
            self.lineas[mitad].iter_mut().for_each(Linea::limpiar);
        }
        self.filtros = [0.0; 2];
    }

    #[allow(clippy::needless_range_loop)]
    fn procesar(&mut self, entrada: f32, tamano: f32, amortiguacion: f32) -> [f32; 2] {
        let decaimiento = 0.5 + 0.45 * tamano;
        let paso = 1.0 - 0.7 * amortiguacion;
        let mut x = entrada * 0.5;
        for difusor in &mut self.difusores {
            x = difusor.procesar(x);
        }
        let colas = [self.lineas[1][1].salida(), self.lineas[0][1].salida()];
        for mitad in 0..2 {
            let mut v = x + colas[mitad] * decaimiento;
            if self.modular {
                let desvio = (1.0 + (TAU * self.fase + mitad as f32 * PI).sin()) * 8.0 * self.escala;
                let ap = &mut self.tanque[mitad][0];
                let retrasado = leer_interpolado(&ap.linea.buffer, ap.linea.indice + 1, ap.linea.buffer.len() as f32 - 1.0 - desvio);
                let w = v - ap.ganancia * retrasado;
                ap.linea.escribir(w);
                v = retrasado + ap.ganancia * w;
            } else {
                v = self.tanque[mitad][0].procesar(v);
            }
            let retrasado = self.lineas[mitad][0].salida();
            self.lineas[mitad][0].escribir(v);
            self.filtros[mitad] += (retrasado - self.filtros[mitad]) * paso;
            let v = self.tanque[mitad][1].procesar(self.filtros[mitad] * decaimiento);
            self.lineas[mitad][1].escribir(v);
        }
        self.fase = (self.fase + 0.7 / self.fs).fract();
        let mut salida = [0.0; 2];
        for (canal, tomas) in SALIDAS_PLACA.iter().enumerate() {
            salida[canal] = tomas
                .iter()
                .map(|&(cual, toma, signo)| {
                    let toma = (toma as f32 * self.escala) as usize;
                    signo * self.lineas[cual / 2][cual % 2].leer(toma)
                })
                .sum::<f32>()
                * 0.6;
        }
        salida
    }
}

struct Resorte {
    banda: [Biquad; 2],
    etapas: [[(f32, f32); ETAPAS_RESORTE]; 2],
    lazos: [Linea; 2],
    filtros: [f32; 2],
}

impl Default for Resorte {
    fn default() -> Self {
        Self {
            banda: [Biquad::default(); 2],
            etapas: [[(0.0, 0.0); ETAPAS_RESORTE]; 2],
            lazos: [Linea::default(), Linea::default()],
            filtros: [0.0; 2],
        }
    }
}

impl Resorte {
    fn preparar(&mut self, frecuencia: f32) {
        self.banda[0].configurar(Forma::PasaAltos(0.7), 150.0, frecuencia, 0.0);
        self.banda[1].configurar(Forma::PasaBajos(0.7), 5_000.0, frecuencia, 0.0);
        for (canal, ms) in LAZO_RESORTE_MS.iter().enumerate() {
            self.lazos[canal] = Linea::nueva((ms / 1000.0 * frecuencia) as usize);
        }
    }

    fn limpiar(&mut self) {
        self.banda.iter_mut().for_each(Biquad::reiniciar);
        self.etapas = [[(0.0, 0.0); ETAPAS_RESORTE]; 2];
        self.lazos.iter_mut().for_each(Linea::limpiar);
        self.filtros = [0.0; 2];
    }

    #[allow(clippy::needless_range_loop)]
    fn procesar(&mut self, entrada: f32, tamano: f32, amortiguacion: f32) -> [f32; 2] {
        let x = self.banda[0].procesar(entrada);
        let x = self.banda[1].procesar(x);
        let realimentacion = 0.55 + 0.4 * tamano;
        let paso = 1.0 - 0.6 * amortiguacion;
        let mut salida = [0.0; 2];
        for canal in 0..2 {
            let mut v = x + self.lazos[canal].salida() * realimentacion;
            for (entrada_previa, salida_previa) in self.etapas[canal].iter_mut() {
                let y = COEF_RESORTE * v + *entrada_previa - COEF_RESORTE * *salida_previa;
                *entrada_previa = v;
                *salida_previa = y;
                v = y;
            }
            self.filtros[canal] += (v - self.filtros[canal]) * paso;
            self.lazos[canal].escribir(self.filtros[canal].tanh());
            salida[canal] = v * 0.5;
        }
        salida
    }
}

#[derive(Default)]
struct Shimmer {
    sala: Sala,
    granos: Granos,
    cabeza: Cabeza,
    vuelta: f32,
}

#[derive(Default)]
struct Modulada {
    placa: Placa,
    lineas: [Vec<f32>; 2],
    escritura: usize,
    fase: f32,
    fs: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Tipo {
    Sala,
    Placa,
    Resorte,
    Shimmer,
    Modulada,
}

impl Tipo {
    fn desde(valor: f32) -> Self {
        match valor.round() as i32 {
            1 => Tipo::Placa,
            2 => Tipo::Resorte,
            3 => Tipo::Shimmer,
            4 => Tipo::Modulada,
            _ => Tipo::Sala,
        }
    }
}

pub struct Reverb {
    sala: Sala,
    placa: Placa,
    resorte: Resorte,
    shimmer: Shimmer,
    modulada: Modulada,
    tipo: Tipo,
    previo: Tipo,
    pedido: Tipo,
    fundido: Rampa,
    tamano: Rampa,
    amortiguacion: Rampa,
    mezcla: Rampa,
    brillo: Rampa,
    cola: f32,
}

impl Default for Reverb {
    fn default() -> Self {
        let mut fundido = Rampa::nueva(30.0);
        fundido.fijar(1.0);
        Self {
            sala: Sala::default(),
            placa: Placa::default(),
            resorte: Resorte::default(),
            shimmer: Shimmer::default(),
            modulada: Modulada::default(),
            tipo: Tipo::Sala,
            previo: Tipo::Sala,
            pedido: Tipo::Sala,
            fundido,
            tamano: Rampa::nueva(50.0),
            amortiguacion: Rampa::nueva(50.0),
            mezcla: Rampa::nueva(30.0),
            brillo: Rampa::nueva(50.0),
            cola: 0.0,
        }
    }
}

impl Reverb {
    fn limpiar(&mut self, tipo: Tipo) {
        match tipo {
            Tipo::Sala => self.sala.limpiar(),
            Tipo::Placa => self.placa.limpiar(),
            Tipo::Resorte => self.resorte.limpiar(),
            Tipo::Shimmer => {
                self.shimmer.sala.limpiar();
                self.shimmer.granos.reiniciar();
                self.shimmer.cabeza.reiniciar();
                self.shimmer.vuelta = 0.0;
            }
            Tipo::Modulada => {
                self.modulada.placa.limpiar();
                self.modulada.lineas.iter_mut().for_each(|l| l.fill(0.0));
            }
        }
    }

    fn mojado(&mut self, tipo: Tipo, entrada: f32, tamano: f32, amortiguacion: f32, brillo: f32) -> [f32; 2] {
        match tipo {
            Tipo::Sala => self.sala.procesar(entrada, tamano, amortiguacion),
            Tipo::Placa => self.placa.procesar(entrada, tamano, amortiguacion),
            Tipo::Resorte => self.resorte.procesar(entrada, tamano, amortiguacion),
            Tipo::Shimmer => {
                let sh = &mut self.shimmer;
                let salida = sh.sala.procesar(entrada + sh.vuelta, tamano, amortiguacion);
                sh.granos.escribir(0.5 * (salida[0] + salida[1]));
                let subida = sh.granos.leer(&mut sh.cabeza, OCTAVA);
                sh.granos.avanzar();
                sh.vuelta = (subida * brillo * (0.72 - 0.54 * tamano)).tanh();
                salida
            }
            Tipo::Modulada => {
                let m = &mut self.modulada;
                let placa = m.placa.procesar(entrada, tamano, amortiguacion);
                let largo = m.lineas[0].len();
                let mut salida = [0.0; 2];
                for canal in 0..2 {
                    m.lineas[canal][m.escritura] = placa[canal];
                    let lfo = 0.5 + 0.5 * (TAU * m.fase + canal as f32 * PI * 0.5).sin();
                    let retardo = (1.0 + CHORUS_MS * lfo) * m.fs / 1000.0;
                    let corrido = leer_interpolado(&m.lineas[canal], m.escritura, retardo);
                    salida[canal] = 0.5 * (placa[canal] + corrido) * 1.3;
                }
                m.escritura = (m.escritura + 1) % largo;
                m.fase = (m.fase + CHORUS_HZ / m.fs).fract();
                salida
            }
        }
    }
}

impl Reverb {
    fn cambiar_tipo(&mut self) {
        if self.pedido != self.tipo && self.fundido.estable() {
            self.previo = self.tipo;
            self.tipo = self.pedido;
            self.limpiar(self.tipo);
            self.fundido.fijar(0.0);
            self.fundido.objetivo(1.0);
        }
    }
}

impl Pedal for Reverb {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.sala.preparar(frecuencia);
        self.placa.preparar(frecuencia, false);
        self.resorte.preparar(frecuencia);
        self.shimmer.sala.preparar(frecuencia);
        self.shimmer.granos.preparar(frecuencia);
        self.modulada.placa.preparar(frecuencia, true);
        self.modulada.fs = frecuencia;
        let largo = ((CHORUS_MS + 2.0) / 1000.0 * frecuencia) as usize + 4;
        self.modulada.lineas = [vec![0.0; largo], vec![0.0; largo]];
        self.modulada.escritura = 0;
        for rampa in [&mut self.tamano, &mut self.amortiguacion, &mut self.mezcla, &mut self.brillo, &mut self.fundido] {
            rampa.preparar(frecuencia);
        }
        self.fundido.fijar(1.0);
    }

    fn reiniciar(&mut self) {
        self.limpiar(self.pedido);
        for rampa in [&mut self.tamano, &mut self.amortiguacion, &mut self.mezcla, &mut self.brillo] {
            rampa.saltar();
        }
        self.tipo = self.pedido;
        self.previo = self.tipo;
        self.fundido.fijar(1.0);
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.tamano
            .objetivo(valor(valores, "tamano", 0.6).clamp(0.0, 1.0));
        self.amortiguacion
            .objetivo(valor(valores, "amortiguacion", 0.4).clamp(0.0, 1.0));
        self.mezcla
            .objetivo(valor(valores, "mezcla", 0.3).clamp(0.0, 1.0));
        self.brillo
            .objetivo(valor(valores, "brillo", 0.5).clamp(0.0, 1.0));
        self.pedido = Tipo::desde(valor(valores, "tipo", 0.0));
        self.cambiar_tipo();
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        self.cambiar_tipo();
        self.cola = 0.0;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let tamano = self.tamano.siguiente();
            let amortiguacion = self.amortiguacion.siguiente();
            let mezcla = self.mezcla.siguiente();
            let brillo = self.brillo.siguiente();
            let m = self.fundido.siguiente();
            let entrada = *l + *r;
            let mut mojado = self.mojado(self.tipo, entrada, tamano, amortiguacion, brillo);
            if m < 1.0 {
                let viejo = self.mojado(self.previo, entrada, tamano, amortiguacion, brillo);
                for canal in 0..2 {
                    mojado[canal] = viejo[canal] + (mojado[canal] - viejo[canal]) * m;
                }
            }
            self.cola = self.cola.max(mojado[0].abs()).max(mojado[1].abs());
            *l = *l * (1.0 - mezcla) + mojado[0] * mezcla;
            *r = *r * (1.0 - mezcla) + mojado[1] * mezcla;
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.cola, 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const TIPICO: &[(&str, f32)] = &[("tamano", 0.7), ("amortiguacion", 0.4), ("mezcla", 0.35)];

    #[test]
    fn mezcla_cero_es_identidad() {
        comprobar_identidad(
            &mut Reverb::default(),
            &[("tamano", 1.0), ("amortiguacion", 0.2), ("mezcla", 0.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(
            &mut Reverb::default(),
            &[("tamano", 1.0), ("amortiguacion", 0.0), ("mezcla", 1.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Reverb::default(), TIPICO);
    }

    #[test]
    fn reverb_tiene_cola() {
        let fs = 48_000.0;
        let mut pedal = Reverb::default();
        listo(&mut pedal, fs, TIPICO);
        let mut izq = impulso(48_000);
        let mut der = impulso(48_000);
        procesar(&mut pedal, &mut izq, &mut der, 256);
        let tramos: Vec<f32> = (0..4)
            .map(|i| energia(&izq[4_800 + i * 4_800..9_600 + i * 4_800]))
            .collect();
        assert!(tramos[0] > 0.0);
        assert!(
            tramos.windows(2).all(|w| w[1] < w[0]),
            "la cola no decae: {tramos:?}"
        );
    }

    fn huella(pares: &[(&str, f32)]) -> (f64, f64) {
        let mut pedal = Reverb::default();
        listo(&mut pedal, 48_000.0, pares);
        let original: Vec<f32> = rasgueos(-12.0, 1.0, 48_000.0);
        let (mut izq, mut der) = (original.clone(), original);
        procesar(&mut pedal, &mut izq, &mut der, 64);
        (
            izq.iter().chain(&der).map(|x| f64::from(x.abs())).sum(),
            izq.iter().zip(&der).enumerate().map(|(i, (a, b))| f64::from(a - b) * (i % 97) as f64).sum(),
        )
    }

    fn con(tipo: f32, pares: &[(&'static str, f32)]) -> Vec<(&'static str, f32)> {
        let mut todo = vec![("tipo", tipo)];
        todo.extend_from_slice(pares);
        todo
    }

    fn salida(pares: &[(&str, f32)], entrada: &[f32]) -> Vec<f32> {
        let mut pedal = Reverb::default();
        listo(&mut pedal, 48_000.0, pares);
        let (mut izq, mut der) = (entrada.to_vec(), entrada.to_vec());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        izq
    }

    fn agudos(senal: &[f32]) -> f32 {
        senal.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / energia(senal).max(1e-12)
    }

    fn banda(senal: &[f32], centro: f32) -> f32 {
        (-16..=16)
            .map(|k| {
                let f = centro + k as f32 * 1.25;
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for (n, x) in senal.iter().enumerate() {
                    let w = std::f32::consts::TAU * f * n as f32 / 48_000.0;
                    re += x * w.cos();
                    im += x * w.sin();
                }
                re * re + im * im
            })
            .sum()
    }

    const MOJADO: [(&str, f32); 3] = [("tamano", 0.7), ("amortiguacion", 0.3), ("mezcla", 1.0)];

    #[test]
    fn sala_igual_que_antes() {
        let h = huella(&con(0.0, TIPICO));
        assert!((h.0 - 1720.724524570709).abs() < 1e-3 && (h.1 - -2.5748155811888864).abs() < 1e-3, "{h:?}");
    }

    #[test]
    fn cada_tipo_estable_y_sin_asignaciones() {
        for tipo in 0..5 {
            let pares = con(tipo as f32, &[("tamano", 1.0), ("amortiguacion", 0.0), ("mezcla", 1.0), ("brillo", 1.0)]);
            comprobar_estable(&mut Reverb::default(), &pares);
            comprobar_sin_asignaciones(&mut Reverb::default(), &pares);
        }
    }

    #[test]
    fn aguanta_frecuencias_bajas() {
        for tipo in 0..5 {
            let mut pedal = Reverb::default();
            listo(&mut pedal, 8_000.0, &con(tipo as f32, &[("tamano", 1.0), ("mezcla", 1.0)]));
            let mut izq: Vec<f32> = rasgueos(-12.0, 1.0, 8_000.0);
            let mut der = izq.clone();
            procesar(&mut pedal, &mut izq, &mut der, 64);
            assert!(izq.iter().chain(&der).all(|x| x.is_finite() && x.abs() < 4.0), "tipo {tipo}");
        }
    }

    #[test]
    fn cada_tipo_tiene_cola() {
        for tipo in 0..5 {
            let s = salida(&con(tipo as f32, &MOJADO), &impulso(48_000));
            assert!(energia(&s[9_600..19_200]) > 1e-6, "tipo {tipo} sin cola");
        }
    }

    #[test]
    fn placa_mas_brillante_que_sala() {
        let sala = salida(&con(0.0, &MOJADO), &impulso(48_000));
        let placa = salida(&con(1.0, &MOJADO), &impulso(48_000));
        assert!(agudos(&placa[2_400..24_000]) > 1.2 * agudos(&sala[2_400..24_000]));
    }

    #[test]
    fn resorte_dispersa() {
        use crate::dsp::biquad::{Biquad, Forma};
        let s = salida(&con(2.0, &MOJADO), &impulso(48_000));
        let centro = |forma: Forma, hz: f32| {
            let mut f = Biquad::default();
            f.configurar(forma, hz, 48_000.0, 0.0);
            let filtrada: Vec<f32> = s[..2_400].iter().map(|x| f.procesar(*x)).collect();
            let total: f32 = filtrada.iter().map(|x| x * x).sum();
            filtrada.iter().enumerate().map(|(i, x)| i as f32 * x * x).sum::<f32>() / total
        };
        let graves = centro(Forma::PasaBajos(0.7), 300.0);
        let agudos = centro(Forma::PasaAltos(0.7), 2_500.0);
        assert!((graves - agudos).abs() > 48.0, "graves {graves} agudos {agudos}");
    }

    #[test]
    fn shimmer_sube_la_octava() {
        let entrada: Vec<f32> = seno(220.0, 0.3, 96_000, 48_000.0).iter().enumerate().map(|(i, x)| if i < 24_000 { *x } else { 0.0 }).collect();
        let proporcion = |tipo| {
            let s = salida(&con(tipo, &[("tamano", 0.8), ("amortiguacion", 0.2), ("mezcla", 1.0), ("brillo", 1.0)]), &entrada);
            let cola = &s[48_000..96_000];
            banda(cola, 440.0) / banda(cola, 220.0)
        };
        let (shimmer, sala) = (proporcion(3.0), proporcion(0.0));
        assert!(shimmer > 5.0 * sala && shimmer > 0.2, "shimmer {shimmer} sala {sala}");
    }

    #[test]
    fn shimmer_acotado() {
        let nivel = |tipo: f32| {
            let mut pedal = Reverb::default();
            listo(&mut pedal, 48_000.0, &con(tipo, &[("tamano", 1.0), ("amortiguacion", 0.0), ("mezcla", 1.0), ("brillo", 1.0)]));
            let (mut izq, mut der) = (ruido(48_000 * 8, 3), ruido(48_000 * 8, 4));
            procesar(&mut pedal, &mut izq, &mut der, 256);
            assert!(izq.iter().all(|x| x.is_finite()));
            (rms_db(&izq[48_000 * 2..48_000 * 3]), rms_db(&izq[48_000 * 7..]))
        };
        let (_, sala_final) = nivel(0.0);
        let (temprano, final_) = nivel(3.0);
        assert!(final_ < sala_final + 6.0, "shimmer {final_} dB contra sala {sala_final} dB");
        assert!(final_ < temprano + 1.0, "crece: {temprano} → {final_}");
    }

    #[test]
    fn modulada_no_es_estatica() {
        let entrada = seno(440.0, 0.3, 96_000, 48_000.0);
        let placa = salida(&con(1.0, &MOJADO), &entrada);
        let modulada = salida(&con(4.0, &MOJADO), &entrada);
        let diferencia: f32 = placa[48_000..].iter().zip(&modulada[48_000..]).map(|(a, b)| (a - b).abs()).sum();
        assert!(diferencia > 100.0, "{diferencia}");
    }

    #[test]
    fn cambiar_tipo_no_da_golpe() {
        for (de, a) in [(0.0, 1.0), (1.0, 2.0), (2.0, 3.0), (3.0, 4.0), (4.0, 0.0)] {
            let base = [("tamano", 0.7), ("amortiguacion", 0.3), ("mezcla", 0.4), ("brillo", 0.5)];
            let mut pedal = Reverb::default();
            listo(&mut pedal, 48_000.0, &con(de, &base));
            let original = seno(220.0, 0.3, 96_000, 48_000.0);
            let (mut izq, mut der) = (original.clone(), original.clone());
            for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
                if n == 900 {
                    pedal.aplicar(&valores(&con(a, &base)));
                }
                pedal.procesar(i, d);
            }
            let salto = salto_maximo(&izq[40_000..]);
            assert!(salto < 0.15, "{de} a {a}: salto de {salto}");
        }
    }

    #[test]
    fn tipos_con_volumen_parecido() {
        let entrada = rasgueos(-12.0, 2.0, 48_000.0);
        let nivel = |tipo| rms_db(&salida(&con(tipo, &MOJADO), &entrada)[24_000..]);
        let referencia = nivel(0.0);
        for tipo in [1.0, 2.0, 3.0, 4.0] {
            let db = nivel(tipo) - referencia;
            assert!(db.abs() < 6.0, "tipo {tipo}: {db} dB");
        }
    }

    #[test]
    fn shimmer_siempre_se_apaga() {
        let mut entrada = rasgueos(-12.0, 1.0, 48_000.0);
        entrada.resize(48_000 * 10, 0.0);
        for (tamano, amortiguacion) in [(0.0, 0.0), (0.0, 0.4), (0.25, 0.4), (0.5, 0.0), (0.75, 0.4), (1.0, 0.0)] {
            let s = salida(&con(3.0, &[("tamano", tamano), ("amortiguacion", amortiguacion), ("mezcla", 1.0), ("brillo", 1.0)]), &entrada);
            let (temprano, tarde) = (rms_db(&s[96_000..144_000]), rms_db(&s[432_000..]));
            assert!(tarde < temprano - 20.0, "tamaño {tamano}: {temprano} dB a los 2 s, {tarde} dB a los 9 s");
        }
    }
}

