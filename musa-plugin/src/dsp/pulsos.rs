use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use musa_catalogo::PEDALES;

const ATAQUE_RAPIDO_MS: f32 = 30.0;
const ATAQUE_LENTO_MS: f32 = 60.0;
const CAIDA_MS: f32 = 140.0;
const RAZON_ATAQUE: f32 = 1.5;
const PISO_ATAQUE: f32 = 0.008;
const ESPERA_MS: f32 = 90.0;
const FS_FONDO: f32 = 4_000.0;
const CORTE_FONDO_HZ: f32 = 1_000.0;
const VENTANA_FONDO: usize = 384;
const SALTO_FONDO: usize = 200;
const RETRASO_MINIMO: usize = 3;
const RETRASO_MAXIMO: usize = 110;
const PROMEDIO_CLARIDAD: f32 = 0.06;
const CLARIDAD_DE_NOTA: f32 = 0.72;

struct Fondo {
    cada: usize,
    cuenta: usize,
    coef: f32,
    filtro: [f32; 2],
    suma: f32,
    ventana: [f32; VENTANA_FONDO],
    lugar: usize,
    faltan: usize,
    claridad: f32,
    parejo: bool,
}

impl Default for Fondo {
    fn default() -> Self {
        Self {
            cada: 12,
            cuenta: 0,
            coef: 0.0,
            filtro: [0.0; 2],
            suma: 0.0,
            ventana: [0.0; VENTANA_FONDO],
            lugar: 0,
            faltan: SALTO_FONDO,
            claridad: 1.0,
            parejo: false,
        }
    }
}

impl Fondo {
    fn preparar(&mut self, fs: f32) {
        *self = Self {
            cada: ((fs / FS_FONDO).round() as usize).max(1),
            coef: 1.0 - (-std::f32::consts::TAU * CORTE_FONDO_HZ / fs).exp(),
            ..Self::default()
        };
    }

    fn escuchar(&mut self, x: f32) {
        self.filtro[0] += self.coef * (x - self.filtro[0]);
        self.filtro[1] += self.coef * (self.filtro[0] - self.filtro[1]);
        self.suma += self.filtro[1];
        self.cuenta += 1;
        if self.cuenta < self.cada {
            return;
        }
        self.ventana[self.lugar] = self.suma / self.cada as f32;
        self.lugar = (self.lugar + 1) % VENTANA_FONDO;
        (self.cuenta, self.suma) = (0, 0.0);
        self.faltan -= 1;
        if self.faltan == 0 {
            self.faltan = SALTO_FONDO;
            self.analizar();
        }
    }

    fn analizar(&mut self) {
        let mut v = self.ventana;
        v.rotate_left(self.lugar);
        let media = v.iter().sum::<f32>() / VENTANA_FONDO as f32;
        v.iter_mut().for_each(|x| *x -= media);
        self.claridad += PROMEDIO_CLARIDAD * (claridad(&v) - self.claridad);
        self.parejo = self.claridad < CLARIDAD_DE_NOTA;
    }
}

fn claridad(v: &[f32; VENTANA_FONDO]) -> f32 {
    let largo = VENTANA_FONDO - RETRASO_MAXIMO;
    let (mut mejor, mut bajo_ya) = (0.0f32, false);
    for retraso in 1..RETRASO_MAXIMO {
        let (cruz, total) = v[..largo]
            .iter()
            .zip(&v[retraso..retraso + largo])
            .fold((0.0f32, 1e-12f32), |(c, t), (a, b)| (c + a * b, t + a * a + b * b));
        let parecido = 2.0 * cruz / total;
        bajo_ya |= parecido < 0.2;
        if bajo_ya && retraso >= RETRASO_MINIMO {
            mejor = mejor.max(parecido);
        }
    }
    mejor
}

#[derive(Default)]
pub struct Pulsos {
    nivel: AtomicU32,
    ataques: AtomicU32,
    parejo: AtomicBool,
    pedales: [[AtomicU32; 3]; PEDALES],
}

impl Pulsos {
    pub fn nivel(&self) -> f32 {
        f32::from_bits(self.nivel.load(Ordering::Relaxed))
    }

    pub fn ataques(&self) -> u32 {
        self.ataques.load(Ordering::Relaxed)
    }

    pub fn parejo(&self) -> bool {
        self.parejo.load(Ordering::Relaxed)
    }

    pub fn pedal(&self, k: usize) -> [f32; 3] {
        std::array::from_fn(|i| f32::from_bits(self.pedales[k][i].load(Ordering::Relaxed)))
    }

    pub fn publicar_pedal(&self, k: usize, valores: [f32; 3]) {
        for (celda, valor) in self.pedales[k].iter().zip(valores) {
            celda.store(valor.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn publicar_entrada(&self, nivel: f32, ataques: u32, parejo: bool) {
        self.nivel.store(nivel.to_bits(), Ordering::Relaxed);
        self.ataques.store(ataques, Ordering::Relaxed);
        self.parejo.store(parejo, Ordering::Relaxed);
    }
}

pub struct Oido {
    rapida: f32,
    lenta: f32,
    nivel: f32,
    espera: usize,
    espera_total: usize,
    ataques: u32,
    coef_rapida: f32,
    coef_lenta: f32,
    coef_caida: f32,
    fondo: Fondo,
}

impl Default for Oido {
    fn default() -> Self {
        let mut oido = Self {
            rapida: 0.0,
            lenta: 0.0,
            nivel: 0.0,
            espera: 0,
            espera_total: 0,
            ataques: 0,
            coef_rapida: 0.0,
            coef_lenta: 0.0,
            coef_caida: 0.0,
            fondo: Fondo::default(),
        };
        oido.preparar(48_000.0);
        oido
    }
}

impl Oido {
    pub fn preparar(&mut self, fs: f32) {
        let coef = |ms: f32| (-1.0 / (ms / 1000.0 * fs)).exp();
        self.coef_rapida = coef(ATAQUE_RAPIDO_MS);
        self.coef_lenta = coef(ATAQUE_LENTO_MS);
        self.coef_caida = coef(CAIDA_MS);
        self.fondo.preparar(fs);
        self.espera_total = (ESPERA_MS / 1000.0 * fs) as usize;
    }

    pub fn escuchar(&mut self, muestras: &[f32]) {
        for x in muestras {
            self.fondo.escuchar(*x);
            let x = x.abs();
            self.nivel = x.max(self.nivel * self.coef_caida);
            self.rapida = x.max(self.rapida * self.coef_rapida);
            self.lenta = self.rapida + self.coef_lenta * (self.lenta - self.rapida);
            self.espera = self.espera.saturating_sub(1);
            if self.espera == 0 && self.rapida > PISO_ATAQUE && self.rapida > RAZON_ATAQUE * self.lenta {
                self.ataques = self.ataques.wrapping_add(1);
                self.espera = self.espera_total;
            }
        }
    }

    pub fn publicar(&self, pulsos: &Pulsos) {
        pulsos.publicar_entrada(self.nivel, self.ataques, self.fondo.parejo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn puas(cada_s: f32, segundos: f32, nivel: f32, hz: f32) -> Vec<f32> {
        (0..(FS * segundos) as usize)
            .map(|i| {
                let t = i as f32 / FS;
                nivel * (-5.0 * (t % cada_s)).exp() * (std::f32::consts::TAU * hz * t).sin()
            })
            .collect()
    }

    fn contar(senal: &[f32]) -> u32 {
        let mut oido = Oido::default();
        senal.chunks(256).for_each(|b| oido.escuchar(b));
        oido.ataques
    }

    #[test]
    fn cuenta_cada_golpe_de_pua() {
        assert_eq!(contar(&puas(0.5, 4.0, 0.3, 196.0)), 8);
        assert_eq!(contar(&puas(0.25, 4.0, 0.1, 82.4)), 16);
        assert_eq!(contar(&puas(0.6, 6.0, 0.5, 41.2)), 10);
    }

    #[test]
    fn una_nota_larga_es_un_solo_golpe() {
        let sostenida: Vec<f32> = (0..96_000)
            .map(|i| 0.3 * (std::f32::consts::TAU * 82.4 * i as f32 / FS).sin())
            .collect();
        assert_eq!(contar(&sostenida), 1);
    }

    #[test]
    fn el_silencio_y_el_siseo_no_cuentan() {
        assert_eq!(contar(&[0.0; 48_000]), 0);
        let siseo: Vec<f32> = crate::dsp::pruebas::ruido(96_000, 4).iter().map(|x| x * 0.005).collect();
        assert_eq!(contar(&siseo), 0);
    }

    fn veces_parejo(senal: &[f32]) -> f32 {
        let mut oido = Oido::default();
        let bloques = senal.chunks(800).skip(120).count() as f32;
        senal.chunks(800).enumerate().filter(|(n, b)| {
            oido.escuchar(b);
            *n >= 120 && oido.fondo.parejo
        }).count() as f32 / bloques
    }

    fn riff(notas: &[f32], cada_s: f32, segundos: f32) -> Vec<f32> {
        let n = (cada_s * FS) as usize;
        (0..(segundos / cada_s) as usize)
            .flat_map(|k| crate::dsp::pruebas::cuerda(notas[k % notas.len()], 0.5, 0.0, n, FS))
            .map(|x| x * 0.2)
            .collect()
    }

    #[test]
    fn tocar_seguido_no_parece_ruido_de_fondo() {
        for (notas, cada) in [(&[92.5, 92.5, 138.6, 92.5, 146.8][..], 0.217), (&[82.4][..], 0.11), (&[440.0, 587.0, 880.0][..], 0.12), (&[110.0][..], 2.0), (&[41.2, 55.0][..], 0.25)] {
            let parejo = veces_parejo(&riff(notas, cada, 10.0));
            assert!(parejo < 0.02, "{notas:?} cada {cada} s: {parejo:.2}");
        }
    }

    #[test]
    fn el_ruido_parejo_si_se_reconoce() {
        let ruido: Vec<f32> = crate::dsp::pruebas::ruido(480_000, 4).iter().map(|x| x * 0.05).collect();
        assert!(veces_parejo(&ruido) > 0.5, "{}", veces_parejo(&ruido));
    }

    #[test]
    #[ignore = "necesita MUSA_WAV"]
    fn el_zumbido_grabado_se_reconoce() {
        let bytes = std::fs::read(std::env::var("MUSA_WAV").unwrap()).unwrap();
        let senal: Vec<f32> = bytes[44..].chunks_exact(4).map(|c| f32::from(i16::from_le_bytes([c[2], c[3]])) / 32_768.0).collect();
        let zumbido = veces_parejo(&senal[168_000..]);
        println!("zumbido {zumbido:.2}");
        assert!(zumbido > 0.9);
    }
}
