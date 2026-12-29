use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const CAPACIDAD: usize = 1 << 15;
const FS_GRUESA: f32 = 12_000.0;
const VENTANA_GRUESA: usize = 2_048;
const HZ_MINIMO: f32 = 27.0;
const HZ_MAXIMO: f32 = 1_400.0;
const NIVEL_MINIMO: f32 = 5e-4;
const CLARIDAD: f32 = 0.15;
const NOTAS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub struct Escucha {
    muestras: Vec<AtomicU32>,
    escritura: AtomicUsize,
}

impl Default for Escucha {
    fn default() -> Self {
        Self {
            muestras: (0..CAPACIDAD).map(|_| AtomicU32::new(0)).collect(),
            escritura: AtomicUsize::new(0),
        }
    }
}

impl Escucha {
    pub fn escribir(&self, x: f32) {
        let i = self.escritura.load(Ordering::Relaxed);
        self.muestras[i % CAPACIDAD].store(x.to_bits(), Ordering::Relaxed);
        self.escritura.store(i.wrapping_add(1), Ordering::Release);
    }

    pub fn ultimas(&self, fs: f32) -> Vec<f32> {
        self.recientes(VENTANA_GRUESA * salto(fs))
    }

    pub fn escritas(&self) -> usize {
        self.escritura.load(Ordering::Acquire)
    }

    pub fn recientes(&self, cuantas: usize) -> Vec<f32> {
        let n = cuantas.min(CAPACIDAD / 2);
        let fin = self.escritas();
        (0..n)
            .map(|k| f32::from_bits(self.muestras[fin.wrapping_sub(n - k) % CAPACIDAD].load(Ordering::Relaxed)))
            .collect()
    }
}

fn salto(fs: f32) -> usize {
    (fs / FS_GRUESA).round().max(1.0) as usize
}

fn diferencia(x: &[f32], retardo: usize, ventana: usize) -> f32 {
    x[..ventana]
        .iter()
        .zip(&x[retardo..retardo + ventana])
        .map(|(a, b)| (a - b) * (a - b))
        .sum()
}

pub fn detectar(x: &[f32], fs: f32) -> Option<f32> {
    let potencia = x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    if potencia.sqrt() < NIVEL_MINIMO {
        return None;
    }
    let d = salto(fs);
    let y: Vec<f32> = x.chunks_exact(d).map(|c| c.iter().sum::<f32>() / d as f32).collect();
    let fs_gruesa = fs / d as f32;
    let maximo = (fs_gruesa / HZ_MINIMO) as usize;
    let minimo = (fs_gruesa / HZ_MAXIMO) as usize;
    let ventana = y.len().checked_sub(maximo + 1).filter(|v| *v > maximo)?;
    let mut acumulada = 0.0;
    let curva: Vec<f32> = (0..=maximo)
        .map(|r| {
            let valor = diferencia(&y, r, ventana);
            acumulada += valor;
            if acumulada > 0.0 { valor * r as f32 / acumulada } else { 1.0 }
        })
        .collect();
    let periodo = (minimo.max(1)..maximo).find(|&r| {
        let (antes, aqui, despues) = (curva[r - 1], curva[r], curva[r + 1]);
        let curvatura = antes - 2.0 * aqui + despues;
        aqui <= antes
            && aqui <= despues
            && curvatura > 0.0
            && aqui - (antes - despues).powi(2) / (8.0 * curvatura) < CLARIDAD
    })?;
    let centro = periodo * d;
    let desde = centro.saturating_sub(2 * d).max(1);
    let hasta = centro + 2 * d;
    let ventana = x.len().checked_sub(hasta + 1)?;
    let fina: Vec<f32> = (desde - 1..=hasta + 1).map(|r| diferencia(x, r, ventana)).collect();
    let i = (1..fina.len() - 1).min_by(|a, b| fina[*a].total_cmp(&fina[*b]))?;
    let curvatura = fina[i - 1] - 2.0 * fina[i] + fina[i + 1];
    let ajuste = if curvatura > 0.0 { 0.5 * (fina[i - 1] - fina[i + 1]) / curvatura } else { 0.0 };
    Some(fs / ((desde - 1 + i) as f32 + ajuste.clamp(-1.0, 1.0)))
}

pub fn nota(hz: f32) -> (String, f32) {
    let midi = 69.0 + 12.0 * (hz / 440.0).log2();
    let cercana = midi.round();
    let n = cercana as i32;
    (
        format!("{}{}", NOTAS[n.rem_euclid(12) as usize], n.div_euclid(12) - 1),
        100.0 * (midi - cercana),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cuerda(hz: f32, fs: f32, fundamental: f32) -> Vec<f32> {
        (0..VENTANA_GRUESA * salto(fs))
            .map(|i| {
                let t = i as f64 / f64::from(fs);
                [fundamental, 0.7, 0.5, 0.3, 0.15]
                    .iter()
                    .enumerate()
                    .map(|(k, a)| 0.05 * a * (std::f64::consts::TAU * f64::from(hz) * (k + 1) as f64 * t).sin() as f32)
                    .sum()
            })
            .collect()
    }

    #[test]
    fn afina_guitarra_y_bajo_con_precision() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [30.87, 41.2, 55.0, 82.41, 110.0, 146.83, 196.0, 246.94, 329.63, 659.3, 1_174.7] {
                for fundamental in [1.0, 0.2] {
                    let hallada = detectar(&cuerda(hz, fs, fundamental), fs).expect("debe oír la nota");
                    let cents = 1_200.0 * (hallada / hz).log2();
                    assert!(cents.abs() < 1.5, "{hz} Hz a {fs}: {hallada} Hz, {cents} cents");
                }
            }
        }
    }

    #[test]
    fn silencio_y_ruido_no_dan_nota() {
        assert_eq!(detectar(&[0.0; 8_192], 48_000.0), None);
        assert_eq!(detectar(&crate::dsp::pruebas::ruido(8_192, 3), 48_000.0), None);
    }

    #[test]
    fn nombra_la_nota_y_los_cents() {
        assert_eq!(nota(440.0), ("A4".to_string(), 0.0));
        assert_eq!(nota(82.41).0, "E2");
        assert_eq!(nota(30.87).0, "B0");
        let (nombre, cents) = nota(111.0);
        assert_eq!(nombre, "A2");
        assert!((cents - 15.7).abs() < 0.2, "{cents}");
    }

    #[test]
    fn la_escucha_devuelve_lo_mas_reciente_en_orden() {
        let escucha = Escucha::default();
        (0..CAPACIDAD + 100).for_each(|i| escucha.escribir(i as f32));
        let x = escucha.ultimas(48_000.0);
        assert_eq!(x.len(), 8_192);
        assert_eq!(x.last(), Some(&((CAPACIDAD + 99) as f32)));
        assert!(x.windows(2).all(|w| w[1] == w[0] + 1.0));
    }
}
