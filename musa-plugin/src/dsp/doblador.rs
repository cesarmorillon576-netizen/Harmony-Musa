use std::collections::BTreeMap;

use super::chorus::leer_interpolado;
use super::{avanzar, valor, Pedal, Rampa};

const RETARDO_MS: f32 = 14.0;
const RETARDO_EXTRA_MS: f32 = 8.0;
const DESVIO_MS: f32 = 0.5;
const DESVIO_EXTRA_MS: f32 = 4.5;
const SUAVIDAD_S: f32 = 0.42;
const CAMBIO_MINIMO_S: f32 = 0.35;
const CAMBIO_EXTRA_S: f32 = 0.55;
const APERTURA_MAXIMA: f32 = 0.99;
const SEMILLA: u32 = 0x9E37_79B9;

pub struct Doblador {
    fs: f32,
    linea: Vec<f32>,
    escritura: usize,
    azar: u32,
    faltan: usize,
    meta: f32,
    desvio: [f32; 2],
    coef: f32,
    apertura: Rampa,
    soltura: Rampa,
    mezcla: Rampa,
    entrada: Rampa,
}

impl Default for Doblador {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            linea: Vec::new(),
            escritura: 0,
            azar: SEMILLA,
            faltan: 0,
            meta: 0.0,
            desvio: [0.0; 2],
            coef: 0.0,
            apertura: Rampa::nueva(30.0),
            soltura: Rampa::nueva(2_500.0),
            mezcla: Rampa::nueva(30.0),
            entrada: Rampa::nueva(15.0),
        }
    }
}

impl Doblador {
    fn sortear(&mut self) -> f32 {
        self.azar ^= self.azar << 13;
        self.azar ^= self.azar >> 17;
        self.azar ^= self.azar << 5;
        self.azar as f32 / u32::MAX as f32
    }

    fn vagar(&mut self) -> f32 {
        if self.faltan == 0 {
            self.meta = self.sortear() * 2.0 - 1.0;
            self.faltan = ((CAMBIO_MINIMO_S + CAMBIO_EXTRA_S * self.sortear()) * self.fs) as usize;
        }
        self.faltan -= 1;
        self.desvio[0] += (self.meta - self.desvio[0]) * self.coef;
        self.desvio[1] += (self.desvio[0] - self.desvio[1]) * self.coef;
        self.desvio[1]
    }
}

impl Pedal for Doblador {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        let maximo = RETARDO_MS + RETARDO_EXTRA_MS + DESVIO_MS + DESVIO_EXTRA_MS;
        self.linea = vec![0.0; (maximo / 1000.0 * frecuencia) as usize + 4];
        self.escritura = 0;
        self.coef = 1.0 - (-1.0 / (SUAVIDAD_S * frecuencia)).exp();
        for rampa in [&mut self.apertura, &mut self.soltura, &mut self.mezcla, &mut self.entrada] {
            rampa.preparar(frecuencia);
        }
    }

    fn reiniciar(&mut self) {
        self.linea.fill(0.0);
        self.escritura = 0;
        self.azar = SEMILLA;
        self.faltan = 0;
        self.desvio = [0.0; 2];
        self.apertura.saltar();
        self.soltura.saltar();
        self.mezcla.saltar();
        self.entrada.fijar(0.0);
        self.entrada.objetivo(1.0);
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.apertura.objetivo(valor(valores, "apertura", 0.9).clamp(0.0, APERTURA_MAXIMA));
        self.soltura.objetivo(valor(valores, "soltura", 0.5).clamp(0.0, 1.0));
        self.mezcla.objetivo(valor(valores, "mezcla", 0.9).clamp(0.0, 1.0));
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let ms_a_muestras = self.fs / 1000.0;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let (apertura, soltura, mezcla) = (self.apertura.siguiente(), self.soltura.siguiente(), self.mezcla.siguiente());
            let desvio = self.vagar() * (DESVIO_MS + DESVIO_EXTRA_MS * soltura);
            let retardo = (RETARDO_MS + RETARDO_EXTRA_MS * soltura + desvio) * ms_a_muestras;
            self.linea[self.escritura] = *r * self.entrada.siguiente();
            let copia = mezcla * leer_interpolado(&self.linea, self.escritura, retardo);
            self.escritura = avanzar(self.escritura, self.linea.len());
            let potencia = mezcla * mezcla;
            let corrida = potencia * apertura;
            let nivel = 1.0 / (1.0 + potencia).sqrt();
            *l = nivel * (*l * (1.0 + corrida).sqrt() + copia * (1.0 - apertura).sqrt());
            *r = nivel * (*r * (1.0 - corrida).sqrt() + copia * (1.0 + apertura).sqrt());
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.desvio[1], 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const FS: f32 = 48_000.0;
    const TIPICO: &[(&str, f32)] = &[("apertura", 0.9), ("soltura", 0.5), ("mezcla", 0.9)];

    fn pasar(pares: &[(&str, f32)], senal: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut pedal = Doblador::default();
        listo(&mut pedal, FS, pares);
        let (mut izq, mut der) = (senal.to_vec(), senal.to_vec());
        procesar(&mut pedal, &mut izq, &mut der, 256);
        (izq.split_off(4_800), der.split_off(4_800))
    }

    fn guitarra() -> Vec<f32> {
        let voces = [110.0, 164.8, 220.0, 277.2].map(|hz| cuerda(hz, 0.6, 0.0, 6 * FS as usize, FS));
        (0..voces[0].len()).map(|i| voces.iter().map(|v| v[i]).sum::<f32>() * 0.3).collect()
    }

    #[test]
    fn mezcla_cero_es_identidad() {
        comprobar_identidad(&mut Doblador::default(), &[("apertura", 1.0), ("soltura", 1.0), ("mezcla", 0.0)]);
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(&mut Doblador::default(), TIPICO);
        comprobar_estable(&mut Doblador::default(), &[("apertura", 1.0), ("soltura", 1.0), ("mezcla", 1.0)]);
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Doblador::default(), TIPICO);
    }

    #[test]
    fn abierto_suena_parejo_y_distinto_en_cada_lado() {
        let senal: Vec<f32> = ruido(5 * FS as usize, 7).windows(12).map(|v| v.iter().sum::<f32>() / 12.0).collect();
        let original = rms_db(&senal[4_800..]);
        for mezcla in [0.3, 0.6, 1.0] {
            let (izq, der) = pasar(&[("apertura", 1.0), ("soltura", 0.5), ("mezcla", mezcla)], &senal);
            for lado in [&izq, &der] {
                assert!((rms_db(lado) - original).abs() < 0.5, "mezcla {mezcla}: {:.2} dB", rms_db(lado) - original);
            }
        }
        let (izq, der) = pasar(&[("apertura", 1.0), ("soltura", 0.5), ("mezcla", 1.0)], &senal);
        let parecido = izq.iter().zip(&der).map(|(a, b)| a * b).sum::<f32>() / (energia(&izq) * energia(&der)).sqrt();
        assert!(parecido.abs() < 0.2, "{parecido}");
    }

    #[test]
    fn en_mono_no_se_cae() {
        let senal = guitarra();
        let original = rms_db(&senal[4_800..]);
        for (apertura, soltura) in [(1.0, 0.0), (0.9, 0.5), (1.0, 1.0)] {
            let (izq, der) = pasar(&[("apertura", apertura), ("soltura", soltura), ("mezcla", 1.0)], &senal);
            let mono: Vec<f32> = izq.iter().zip(&der).map(|(a, b)| 0.5 * (a + b)).collect();
            let caida = rms_db(&mono) - original;
            let peor = mono.chunks_exact(9_600).zip(senal[4_800..].chunks_exact(9_600)).map(|(m, s)| rms_db(m) - rms_db(s)).fold(f32::MAX, f32::min);
            println!("apertura {apertura} soltura {soltura}: mono {caida:.1} dB, peor momento {peor:.1} dB");
            assert!(caida > -4.5, "{caida}");
            assert!(peor > -9.0, "{peor}");
        }
    }

    #[test]
    fn la_segunda_guitarra_no_se_desafina() {
        for (soltura, tope) in [(0.0, 3.0), (0.5, 10.0), (1.0, 18.0)] {
            let mut pedal = Doblador::default();
            listo(&mut pedal, FS, &[("apertura", 1.0), ("soltura", soltura), ("mezcla", 1.0)]);
            let mut peor = 0.0f32;
            let mut previo = 0.0;
            for n in 0..60 * FS as usize {
                let ms = pedal.vagar() * (DESVIO_MS + DESVIO_EXTRA_MS * soltura);
                if n > 0 {
                    peor = peor.max((1_200.0 * (1.0 - (ms - previo) / 1000.0 * FS).log2()).abs());
                }
                previo = ms;
            }
            println!("soltura {soltura}: {peor:.1} cents");
            assert!(peor < tope, "soltura {soltura}: {peor} cents");
        }
    }

    #[test]
    fn mover_soltura_no_desafina() {
        for (desde, hasta) in [(0.0, 1.0), (1.0, 0.0)] {
            let mut pedal = Doblador::default();
            listo(&mut pedal, FS, &[("apertura", 1.0), ("soltura", desde), ("mezcla", 1.0)]);
            pedal.aplicar(&valores(&[("apertura", 1.0), ("soltura", hasta), ("mezcla", 1.0)]));
            let mut previo = None;
            let mut peor = 0.0f32;
            for _ in 0..4 * FS as usize {
                let soltura = pedal.soltura.siguiente();
                let ms = RETARDO_MS + RETARDO_EXTRA_MS * soltura + pedal.vagar() * (DESVIO_MS + DESVIO_EXTRA_MS * soltura);
                if let Some(antes) = previo.replace(f64::from(ms)) {
                    peor = peor.max((1_200.0 * (1.0 - (f64::from(ms) - antes) / 1000.0 * f64::from(FS)).log2()).abs() as f32);
                }
            }
            println!("soltura {desde} a {hasta}: {peor:.1} cents");
            assert!(peor < 18.0, "{peor}");
        }
    }

    #[test]
    fn ninguna_cuerda_se_apaga_en_mono() {
        for hz in [82.4, 110.0, 146.8, 196.0, 246.9, 329.6] {
            let senal = cuerda(hz, 0.6, 0.0, 6 * FS as usize, FS);
            let (izq, der) = pasar(TIPICO, &senal);
            let mono: Vec<f32> = izq.iter().zip(&der).map(|(a, b)| 0.5 * (a + b)).collect();
            let peor = mono.chunks_exact(4_800).zip(senal[4_800..].chunks_exact(4_800)).map(|(m, s)| rms_db(m) - rms_db(s)).fold(f32::MAX, f32::min);
            println!("{hz} Hz: {peor:.1} dB");
            assert!(peor > -9.0, "{hz} Hz: {peor}");
        }
    }

    #[test]
    fn mover_las_perillas_no_truena() {
        let senal = seno(220.0, 0.5, 2 * FS as usize, FS);
        let mut pedal = Doblador::default();
        listo(&mut pedal, FS, &[("apertura", 0.0), ("soltura", 0.0), ("mezcla", 0.2)]);
        let (mut izq, mut der) = (senal.clone(), senal.clone());
        for (n, (a, b)) in izq.chunks_mut(256).zip(der.chunks_mut(256)).enumerate() {
            if n == 100 {
                pedal.aplicar(&valores(&[("apertura", 1.0), ("soltura", 1.0), ("mezcla", 1.0)]));
            }
            pedal.procesar(a, b);
        }
        let limite = 1.6 * salto_maximo(&senal);
        assert!(salto_maximo(&izq) < limite && salto_maximo(&der) < limite);
    }
}
