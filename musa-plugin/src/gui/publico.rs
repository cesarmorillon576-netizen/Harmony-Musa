use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

use crate::afinador::Escucha;

pub const BANDAS: usize = 24;
const FS_BAJA: f32 = 12_000.0;
const VENTANA: usize = 512;
const DESDE_HZ: f32 = 40.0;
const PRIMER_CORTE_HZ: f32 = 75.0;
const HASTA_HZ: f32 = 3_500.0;
const TOPE_DB: f32 = -16.0;
const TOPE_MINIMO_DB: f32 = -40.0;
const TOPE_BAJA_DB_S: f32 = 3.0;
const HOLGURA_DB: f32 = 2.0;
const NOTA_SOBRE_PISO_DB: f32 = 12.0;
const CAIDA_S: f32 = 0.066;
const SIN_AUDIO_S: f32 = 0.1;
const MEMORIA_S: f32 = 0.2;

pub struct Publico {
    bandas: [f32; BANDAS],
    memoria: VecDeque<(f32, [f32; BANDAS])>,
    escritas: usize,
    sin_audio: f32,
    tope_db: f32,
}

impl Default for Publico {
    fn default() -> Self {
        Self { bandas: [0.0; BANDAS], memoria: VecDeque::new(), escritas: 0, sin_audio: 0.0, tope_db: TOPE_MINIMO_DB }
    }
}

fn magnitud(x: &[f32], paso: f32) -> f32 {
    let giro = 2.0 * paso.cos();
    let (a, b) = x.iter().fold((0.0f32, 0.0f32), |(a, b), v| (v + giro * a - b, a));
    (a * a + b * b - giro * a * b).max(0.0).sqrt()
}

fn separar(muestras: &[f32], junta: usize, fs: f32) -> [f32; BANDAS] {
    let largo = (muestras.len() / junta).max(1) as f32;
    let baja: Vec<f32> = muestras
        .chunks_exact(junta)
        .enumerate()
        .map(|(i, c)| c.iter().sum::<f32>() / junta as f32 * (0.5 - 0.5 * (TAU * (i as f32 + 0.5) / largo).cos()))
        .collect();
    let por_linea = fs / junta as f32 / largo;
    let mut bandas = [0.0f32; BANDAS];
    for linea in (DESDE_HZ / por_linea).ceil() as usize..=(HASTA_HZ / por_linea) as usize {
        let hz = linea as f32 * por_linea;
        let lugar = (hz / PRIMER_CORTE_HZ).ln() / (HASTA_HZ / PRIMER_CORTE_HZ).ln() * BANDAS as f32;
        let fuerza = magnitud(&baja, TAU * linea as f32 / largo) * 4.0 / largo;
        let alcance = (por_linea / hz / (HASTA_HZ / PRIMER_CORTE_HZ).ln() * BANDAS as f32 * 0.5).max(0.0);
        let (de, a) = ((lugar - alcance).max(0.0) as usize, (lugar + alcance).max(0.0) as usize);
        for banda in &mut bandas[de.min(BANDAS - 1)..=a.min(BANDAS - 1)] {
            *banda = banda.max(fuerza);
        }
    }
    bandas
}

impl Publico {
    pub fn escuchar(&mut self, escucha: &Escucha, fs: f32, ganancia: f32, piso_db: f32, t: f32, dt: f32) {
        let escritas = escucha.escritas();
        self.sin_audio = if escritas == self.escritas { self.sin_audio + dt } else { 0.0 };
        self.escritas = escritas;
        let caida = (-dt / CAIDA_S).exp();
        self.bandas.iter_mut().for_each(|b| *b *= caida);
        if self.sin_audio < SIN_AUDIO_S {
            let junta = (fs / FS_BAJA).round().max(1.0) as usize;
            let recientes = escucha.recientes(VENTANA * junta);
            let nuevas = if recientes.iter().all(|x| *x == 0.0) { [0.0; BANDAS] } else { separar(&recientes, junta, fs) };
            let niveles = nuevas.map(|nueva| 20.0 * (nueva * ganancia).max(1e-6).log10());
            let fuerte = niveles.iter().copied().fold(f32::MIN, f32::max);
            if fuerte > piso_db + NOTA_SOBRE_PISO_DB {
                self.tope_db = (self.tope_db - TOPE_BAJA_DB_S * dt).max(fuerte + HOLGURA_DB).clamp(TOPE_MINIMO_DB, TOPE_DB);
            }
            for (banda, db) in self.bandas.iter_mut().zip(niveles) {
                let altura = ((db - piso_db) / (self.tope_db - piso_db).max(9.0)).clamp(0.0, 1.0).powf(1.6);
                *banda = banda.max(altura);
            }
        }
        self.memoria.push_back((t, self.bandas));
        while self.memoria.front().is_some_and(|(antes, _)| t - antes > MEMORIA_S) {
            self.memoria.pop_front();
        }
    }

    pub fn hace(&self, t: f32, segundos: f32) -> [f32; BANDAS] {
        let cuando = t - segundos;
        let i = self.memoria.partition_point(|(antes, _)| *antes < cuando);
        match (i.checked_sub(1).and_then(|j| self.memoria.get(j)), self.memoria.get(i)) {
            (Some((a, antes)), Some((b, luego))) => {
                let u = (cuando - a) / (b - a);
                std::array::from_fn(|k| antes[k] + (luego[k] - antes[k]) * u)
            }
            (Some((_, x)), None) | (None, Some((_, x))) => *x,
            _ => [0.0; BANDAS],
        }
    }
}

pub fn asientos(fila: usize) -> impl Iterator<Item = (f32, usize)> {
    let cuantos = 18 + fila * 5;
    (0..cuantos).map(move |k| {
        let u = (k as f32 + 0.5) / cuantos as f32;
        (PI * (1.0 - u), (u * BANDAS as f32) as usize)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn oir(publico: &mut Publico, escucha: &Escucha, senal: &[f32], fs: f32) -> Vec<[f32; BANDAS]> {
        let cuadro = (fs / 60.0) as usize;
        senal
            .chunks(cuadro)
            .enumerate()
            .map(|(n, c)| {
                c.iter().for_each(|x| escucha.escribir(*x));
                publico.escuchar(escucha, fs, 1.0, -62.0, n as f32 / 60.0, 1.0 / 60.0);
                publico.bandas
            })
            .collect()
    }

    fn nota(hz: f32, segundos: f32, cada_s: f32, fs: f32) -> Vec<f32> {
        (0..(fs * segundos) as usize)
            .map(|i| {
                let t = i as f32 / fs;
                0.25 * (-5.0 * (t % cada_s)).exp() * (TAU * hz * t).sin()
            })
            .collect()
    }

    fn mas_viva(bandas: &[f32; BANDAS]) -> usize {
        (0..BANDAS).max_by(|a, b| bandas[*a].total_cmp(&bandas[*b])).unwrap()
    }

    #[test]
    fn graves_a_la_izquierda_y_agudos_a_la_derecha() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            let lugares: Vec<usize> = [41.2, 110.0, 220.0, 440.0, 880.0, 1_760.0, 3_300.0]
                .iter()
                .map(|hz| mas_viva(oir(&mut Publico::default(), &Escucha::default(), &nota(*hz, 0.3, 9.0, fs), fs).last().unwrap()))
                .collect();
            assert!(lugares.windows(2).all(|p| p[0] < p[1]), "{fs}: {lugares:?}");
            assert!(lugares[0] == 0 && lugares[6] >= BANDAS - 2, "{lugares:?}");
        }
        assert!(asientos(6).zip(asientos(6).skip(1)).all(|(a, b)| a.0 > b.0 && a.1 <= b.1 && b.1 < BANDAS));
    }

    #[test]
    fn salta_al_tocar_y_separa_ocho_notas_por_segundo() {
        let escucha = Escucha::default();
        let mut publico = Publico::default();
        let mut senal = vec![0.0; 48_000];
        senal.extend(nota(196.0, 2.0, 0.125, FS));
        let trazo: Vec<f32> = oir(&mut publico, &escucha, &senal, FS).iter().map(|b| b.iter().copied().fold(0.0, f32::max)).collect();
        assert!(trazo[..59].iter().all(|v| *v == 0.0));
        let pico = trazo[60..].iter().copied().fold(0.0, f32::max);
        let tarda = trazo.iter().position(|v| *v >= pico * 0.5).unwrap() - 59;
        println!("mitad en {} ms, pico {pico:.2}", tarda * 1000 / 60);
        assert!(tarda <= 2, "{tarda} cuadros");
        let valles = trazo[70..].windows(3).filter(|v| v[1] < v[0] && v[1] <= v[2]).count();
        assert!((13..=16).contains(&valles), "{valles}");
    }

    #[test]
    #[ignore = "mide rendimiento"]
    fn cuesta_poco_por_cuadro() {
        let (escucha, mut publico) = (Escucha::default(), Publico::default());
        let senal = nota(196.0, 5.0, 0.5, FS);
        let antes = std::time::Instant::now();
        oir(&mut publico, &escucha, &senal, FS);
        println!("{:.3} ms por cuadro", antes.elapsed().as_secs_f64() * 1000.0 / 300.0);
    }

    #[test]
    fn tocar_quedito_tambien_los_levanta() {
        let alto = |publico: &mut Publico, volumen: f32, segundos: f32| {
            let senal: Vec<f32> = nota(196.0, segundos, 0.5, FS).iter().map(|x| x * volumen).collect();
            let trazo = oir(publico, &Escucha::default(), &senal, FS);
            trazo[trazo.len() - 30..].iter().flatten().copied().fold(0.0, f32::max)
        };
        assert!(alto(&mut Publico::default(), 0.06, 1.0) > 0.7);
        let mut publico = Publico::default();
        assert!(alto(&mut publico, 1.0, 1.0) > 0.7);
        assert!(alto(&mut publico, 0.06, 1.0) < 0.6);
        assert!(alto(&mut publico, 0.06, 10.0) > 0.7);
    }

    #[test]
    fn en_silencio_o_sin_audio_se_sientan() {
        let escucha = Escucha::default();
        let mut publico = Publico::default();
        oir(&mut publico, &escucha, &nota(196.0, 0.5, 9.0, FS), FS);
        assert!(publico.bandas.iter().any(|b| *b > 0.3));
        (0..60).for_each(|n| publico.escuchar(&escucha, FS, 1.0, -62.0, 1.0 + n as f32 / 60.0, 1.0 / 60.0));
        assert!(publico.bandas.iter().all(|b| *b < 0.01));
        let siseo: Vec<f32> = crate::dsp::pruebas::ruido(48_000, 4).iter().map(|x| x * 5e-4).collect();
        let quietos = oir(&mut Publico::default(), &Escucha::default(), &siseo, FS);
        assert!(quietos.iter().flatten().all(|b| *b < 0.02));
    }
}
