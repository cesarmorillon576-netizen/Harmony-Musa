use std::collections::BTreeMap;

pub mod biquad;
pub mod cadena;
pub mod chorus;
pub mod compresor;
pub mod delay;
pub mod doblador;
pub mod eq;
pub mod flanger;
pub mod gabinete;
pub mod granos;
pub mod octavador;
pub mod overdrive;
pub mod phaser;
pub mod pulsos;
pub mod puerta;
pub mod rampa;
pub mod reverb;
pub mod tono;
pub mod tremolo;

pub use cadena::Cadena;
pub use rampa::Rampa;

pub trait Pedal: Send {
    fn preparar(&mut self, frecuencia: f32, max_bloque: usize);
    fn reiniciar(&mut self);
    fn aplicar(&mut self, valores: &BTreeMap<String, f32>);
    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]);
    fn pulso(&self) -> [f32; 3] {
        [0.0; 3]
    }
}

pub fn valor(valores: &BTreeMap<String, f32>, clave: &str, defecto: f32) -> f32 {
    valores.get(clave).copied().unwrap_or(defecto)
}

pub fn db_a_ganancia(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub fn avanzar(indice: usize, largo: usize) -> usize {
    if indice + 1 == largo { 0 } else { indice + 1 }
}

pub fn pico_de(izq: &[f32], der: &[f32]) -> f32 {
    izq.iter().chain(der).fold(0.0, |m, x| m.max(x.abs()))
}

pub struct PasaTodo;

impl Pedal for PasaTodo {
    fn preparar(&mut self, _frecuencia: f32, _max_bloque: usize) {}
    fn reiniciar(&mut self) {}
    fn aplicar(&mut self, _valores: &BTreeMap<String, f32>) {}
    fn procesar(&mut self, _izq: &mut [f32], _der: &mut [f32]) {}
}

#[cfg(test)]
pub mod pruebas {
    use std::collections::BTreeMap;

    use super::Pedal;

    pub fn seno(frecuencia: f32, amplitud: f32, muestras: usize, fs: f32) -> Vec<f32> {
        (0..muestras)
            .map(|n| amplitud * (std::f32::consts::TAU * frecuencia * n as f32 / fs).sin())
            .collect()
    }

    pub fn cuerda(hz: f32, fundamental: f32, siseo: f32, muestras: usize, fs: f32) -> Vec<f32> {
        let armonicos = [fundamental, 1.0, 0.7, 0.5, 0.35, 0.25, 0.15];
        let siseos = ruido(muestras, 7);
        (0..muestras)
            .map(|i| {
                let t = i as f64 / f64::from(fs);
                let suma: f32 = armonicos
                    .iter()
                    .enumerate()
                    .map(|(k, a)| {
                        let h = (k + 1) as f64;
                        let f = f64::from(hz) * h * (1.0 + 0.00008 * h * h);
                        a * (std::f64::consts::TAU * f * t + h * h).sin() as f32
                    })
                    .sum();
                0.15 * suma * (-0.6 * t as f32).exp() + siseo * siseos[i]
            })
            .collect()
    }

    pub fn ruido(muestras: usize, semilla: u32) -> Vec<f32> {
        let mut estado = semilla.max(1);
        (0..muestras)
            .map(|_| {
                estado ^= estado << 13;
                estado ^= estado >> 17;
                estado ^= estado << 5;
                estado as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    pub fn rasgueos(nivel_db: f32, segundos: f32, fs: f32) -> Vec<f32> {
        (0..(fs * segundos) as usize)
            .map(|i| {
                let t = i as f32 / fs;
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

    pub fn rms_db(s: &[f32]) -> f32 {
        10.0 * (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).log10()
    }

    pub fn impulso(muestras: usize) -> Vec<f32> {
        let mut senal = vec![0.0; muestras];
        senal[0] = 1.0;
        senal
    }

    pub fn salto_maximo(senal: &[f32]) -> f32 {
        senal
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    pub fn pico(senal: &[f32]) -> f32 {
        senal.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    pub fn energia(senal: &[f32]) -> f32 {
        senal.iter().map(|x| x * x).sum()
    }

    pub fn valores(pares: &[(&str, f32)]) -> BTreeMap<String, f32> {
        pares.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    pub fn procesar(pedal: &mut dyn Pedal, izq: &mut [f32], der: &mut [f32], bloque: usize) {
        for (i, d) in izq.chunks_mut(bloque).zip(der.chunks_mut(bloque)) {
            pedal.procesar(i, d);
        }
    }

    pub fn listo(pedal: &mut dyn Pedal, fs: f32, pares: &[(&str, f32)]) {
        pedal.preparar(fs, 2048);
        pedal.aplicar(&valores(pares));
        pedal.reiniciar();
    }

    pub fn comprobar_identidad(pedal: &mut dyn Pedal, pares: &[(&str, f32)]) {
        let fs = 48_000.0;
        listo(pedal, fs, pares);
        let original = seno(440.0, 0.5, 4800, fs);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(pedal, &mut izq, &mut der, 64);
        for (a, b) in izq.iter().chain(&der).zip(original.iter().chain(&original)) {
            assert!((a - b).abs() < 1e-4, "{a} != {b}");
        }
    }

    pub fn comprobar_estable(pedal: &mut dyn Pedal, pares: &[(&str, f32)]) {
        let fs = 48_000.0;
        listo(pedal, fs, pares);
        let mut izq = ruido(48_000, 7);
        let mut der = ruido(48_000, 11);
        procesar(pedal, &mut izq, &mut der, 256);
        for x in izq.iter().chain(&der) {
            assert!(
                x.is_finite() && x.abs() < 4.0,
                "muestra fuera de rango: {x}"
            );
        }
    }

    pub fn comprobar_sin_asignaciones(pedal: &mut dyn Pedal, pares: &[(&str, f32)]) {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            listo(pedal, fs, pares);
            for bloque in [64, 512, 2048] {
                let mut izq = ruido(bloque, 3);
                let mut der = ruido(bloque, 5);
                assert_no_alloc::assert_no_alloc(|| pedal.procesar(&mut izq, &mut der));
            }
        }
    }
}
