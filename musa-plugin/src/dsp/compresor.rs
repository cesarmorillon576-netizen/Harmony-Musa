use std::collections::BTreeMap;

use super::{db_a_ganancia, valor, Pedal, Rampa};

const SALTO_DE_CAPTURA: f32 = 2.0;

pub struct Compresor {
    fs: f32,
    umbral_db: f32,
    ratio: f32,
    ataque_ms: f32,
    release_ms: f32,
    ganancia: Rampa,
    coef_ataque: f32,
    coef_release: f32,
    envolvente: f32,
}

impl Default for Compresor {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            umbral_db: -20.0,
            ratio: 1.0,
            ataque_ms: 10.0,
            release_ms: 100.0,
            ganancia: Rampa::nueva(30.0),
            coef_ataque: 0.0,
            coef_release: 0.0,
            envolvente: 0.0,
        }
    }
}

fn coeficiente(ms: f32, fs: f32) -> f32 {
    (-1.0 / (ms.max(0.1) / 1000.0 * fs)).exp()
}

impl Compresor {
    fn calcular_coeficientes(&mut self) {
        self.coef_ataque = coeficiente(self.ataque_ms, self.fs);
        self.coef_release = coeficiente(self.release_ms, self.fs);
    }
}

impl Pedal for Compresor {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.ganancia.preparar(frecuencia);
        self.calcular_coeficientes();
    }

    fn reiniciar(&mut self) {
        self.envolvente = 0.0;
        self.ganancia.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.umbral_db = valor(valores, "umbral_db", -20.0);
        self.ratio = valor(valores, "ratio", 4.0).max(1.0);
        self.ataque_ms = valor(valores, "ataque_ms", 10.0);
        self.release_ms = valor(valores, "release_ms", 100.0);
        self.calcular_coeficientes();
        let ganancia = db_a_ganancia(valor(valores, "ganancia_db", 0.0).clamp(0.0, 24.0));
        self.ganancia.objetivo(ganancia);
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let pendiente = 1.0 - 1.0 / self.ratio;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let nivel = l.abs().max(r.abs());
            if nivel > self.envolvente * SALTO_DE_CAPTURA {
                self.envolvente = nivel;
            } else {
                let coef = if nivel > self.envolvente {
                    self.coef_ataque
                } else {
                    self.coef_release
                };
                self.envolvente = nivel + coef * (self.envolvente - nivel);
            }
            let nivel_db = 20.0 * self.envolvente.max(1e-6).log10();
            let reduccion_db = (nivel_db - self.umbral_db).max(0.0) * pendiente;
            let g = db_a_ganancia(-reduccion_db) * self.ganancia.siguiente();
            *l *= g;
            *r *= g;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const TIPICO: &[(&str, f32)] = &[
        ("umbral_db", -24.0),
        ("ratio", 4.0),
        ("ataque_ms", 10.0),
        ("release_ms", 120.0),
        ("ganancia_db", 6.0),
    ];

    #[test]
    fn tras_silencio_la_primera_nota_no_da_golpe() {
        let mut pedal = Compresor::default();
        listo(
            &mut pedal,
            48_000.0,
            &[
                ("umbral_db", -35.0),
                ("ratio", 4.0),
                ("ataque_ms", 5.0),
                ("release_ms", 200.0),
                ("ganancia_db", 18.0),
            ],
        );
        let mut senal = vec![0.0; 24_000];
        senal.extend(seno(196.0, 10f32.powf(-10.0 / 20.0), 24_000, 48_000.0));
        let (mut izq, mut der) = (senal.clone(), senal.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let inicio = &izq[24_000..24_480];
        let estable = &izq[36_000..36_480];
        let golpe_db = rms_db(inicio) - rms_db(estable);
        assert!(
            golpe_db < 2.0,
            "la primera nota sale {golpe_db:.1} dB más fuerte"
        );
    }

    #[test]
    fn ratio_uno_es_identidad() {
        comprobar_identidad(
            &mut Compresor::default(),
            &[("umbral_db", -30.0), ("ratio", 1.0), ("ganancia_db", 0.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(&mut Compresor::default(), TIPICO);
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Compresor::default(), TIPICO);
    }

    #[test]
    fn compresor_reduce_picos() {
        let fs = 48_000.0;
        let mut pedal = Compresor::default();
        listo(
            &mut pedal,
            fs,
            &[
                ("umbral_db", -20.0),
                ("ratio", 4.0),
                ("ataque_ms", 5.0),
                ("release_ms", 100.0),
                ("ganancia_db", 0.0),
            ],
        );
        let mut izq = seno(440.0, 1.0, 9600, fs);
        let mut der = izq.clone();
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let pico_db = 20.0 * pico(&izq[2400..]).log10();
        assert!(pico_db <= -10.0, "pico de {pico_db} dB");
    }

    fn magnitud(senal: &[f32], frecuencia: f32) -> f32 {
        let w = std::f32::consts::TAU * frecuencia / 48_000.0;
        let (re, im) = senal.iter().enumerate().fold((0.0f32, 0.0f32), |(re, im), (n, x)| {
            (re + x * (w * n as f32).cos(), im - x * (w * n as f32).sin())
        });
        (re * re + im * im).sqrt()
    }

    #[test]
    fn comprimir_no_distorsiona() {
        for (frecuencia, nivel_db) in [(82.4, -6.0), (110.0, -12.0), (196.0, -6.0), (440.0, -18.0)] {
            let mut pedal = Compresor::default();
            listo(&mut pedal, 48_000.0, &[("umbral_db", -26.0), ("ratio", 5.0), ("ataque_ms", 10.0), ("release_ms", 180.0), ("ganancia_db", 6.0)]);
            let entrada = seno(frecuencia, 10f32.powf(nivel_db / 20.0), 96_000, 48_000.0);
            let (mut izq, mut der) = (entrada.clone(), entrada);
            procesar(&mut pedal, &mut izq, &mut der, 64);
            let cola = &izq[48_000..];
            let base = magnitud(cola, frecuencia);
            let armonicos: f32 = (2..=6).map(|k| magnitud(cola, frecuencia * k as f32).powi(2)).sum::<f32>().sqrt();
            let thd = 100.0 * armonicos / base;
            assert!(thd < 1.0, "{frecuencia} Hz a {nivel_db} dB: distorsión {thd:.2} %");
        }
    }
}

