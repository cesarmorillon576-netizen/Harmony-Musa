use std::collections::BTreeMap;

use super::{db_a_ganancia, valor, Pedal, Rampa};

const RODILLA_DB: f32 = 6.0;
const EXCESO_NORMAL_DB: f32 = 3.0;
const ATAQUE_MINIMO_MS: f32 = 1.0;
const SOSTEN_MS: f32 = 25.0;
const CAIDA_PICO_MS: f32 = 10.0;

pub struct Compresor {
    fs: f32,
    umbral_db: f32,
    ratio: f32,
    ataque_ms: f32,
    release_ms: f32,
    ganancia: Rampa,
    mezcla: Rampa,
    coef_release: f32,
    coef_pico: f32,
    pico: f32,
    sosten: usize,
    reduccion_db: f32,
}

impl Default for Compresor {
    fn default() -> Self {
        let mut mezcla = Rampa::nueva(30.0);
        mezcla.fijar(1.0);
        Self {
            fs: 48_000.0,
            umbral_db: -20.0,
            ratio: 1.0,
            ataque_ms: 10.0,
            release_ms: 100.0,
            ganancia: Rampa::nueva(30.0),
            mezcla,
            coef_release: 0.0,
            coef_pico: 0.0,
            pico: 0.0,
            sosten: 0,
            reduccion_db: 0.0,
        }
    }
}

fn coeficiente(ms: f32, fs: f32) -> f32 {
    (-1.0 / (ms.max(0.1) / 1000.0 * fs)).exp()
}

impl Compresor {
    fn calcular_coeficientes(&mut self) {
        self.coef_release = coeficiente(self.release_ms, self.fs);
        self.coef_pico = coeficiente(CAIDA_PICO_MS, self.fs);
    }

    fn seguir_pico(&mut self, nivel: f32) {
        if nivel >= self.pico {
            self.pico = nivel;
            self.sosten = (SOSTEN_MS / 1000.0 * self.fs) as usize;
        } else if self.sosten > 0 {
            self.sosten -= 1;
        } else {
            self.pico = nivel + self.coef_pico * (self.pico - nivel);
        }
    }

    fn reduccion_deseada(&self) -> f32 {
        let sobra = 20.0 * self.pico.max(1e-6).log10() - self.umbral_db;
        let pasado = if sobra.abs() < RODILLA_DB / 2.0 {
            (sobra + RODILLA_DB / 2.0).powi(2) / (2.0 * RODILLA_DB)
        } else {
            sobra.max(0.0)
        };
        pasado * (1.0 - 1.0 / self.ratio)
    }

    fn mover_reduccion(&mut self) {
        let falta = self.reduccion_deseada() - self.reduccion_db;
        if falta > 0.0 {
            let prisa = 1.0 + (falta / EXCESO_NORMAL_DB).powi(2);
            let ms = (self.ataque_ms / prisa).max(ATAQUE_MINIMO_MS);
            self.reduccion_db += falta * (1000.0 / (ms * self.fs)).min(1.0);
        } else {
            self.reduccion_db += falta * (1.0 - self.coef_release);
        }
    }
}

impl Pedal for Compresor {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.ganancia.preparar(frecuencia);
        self.mezcla.preparar(frecuencia);
        self.calcular_coeficientes();
    }

    fn reiniciar(&mut self) {
        self.pico = 0.0;
        self.sosten = 0;
        self.reduccion_db = 0.0;
        self.ganancia.saltar();
        self.mezcla.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.umbral_db = valor(valores, "umbral_db", -20.0);
        self.ratio = valor(valores, "ratio", 4.0).max(1.0);
        self.ataque_ms = valor(valores, "ataque_ms", 10.0);
        self.release_ms = valor(valores, "release_ms", 100.0);
        self.calcular_coeficientes();
        let ganancia = db_a_ganancia(valor(valores, "ganancia_db", 0.0).clamp(0.0, 24.0));
        self.ganancia.objetivo(ganancia);
        self.mezcla.objetivo(valor(valores, "mezcla", 1.0).clamp(0.0, 1.0));
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            self.seguir_pico(l.abs().max(r.abs()));
            self.mover_reduccion();
            let mezcla = self.mezcla.siguiente();
            let g = db_a_ganancia(-self.reduccion_db) * self.ganancia.siguiente() * mezcla + (1.0 - mezcla);
            *l *= g;
            *r *= g;
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.reduccion_db, 0.0, 0.0]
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
        let estable = rms_db(&izq[36_000..36_480]);
        let golpe = rms_db(&izq[24_000..24_480]) - estable;
        let despues = rms_db(&izq[24_240..24_720]) - estable;
        assert!(golpe < 5.5, "la púa sale {golpe:.1} dB más fuerte");
        assert!(despues < 1.5, "a los 5 ms sigue {despues:.1} dB más fuerte");
    }

    fn curva_al_atacar(ataque_ms: f32) -> Vec<f32> {
        let mut pedal = Compresor::default();
        listo(&mut pedal, 48_000.0, &[("umbral_db", -28.0), ("ratio", 6.0), ("ataque_ms", ataque_ms), ("release_ms", 100.0), ("ganancia_db", 0.0)]);
        let mut izq: Vec<f32> = cuerda(82.4, 0.5, 0.0, 24_000, 48_000.0).iter().map(|x| x * 0.1).collect();
        izq.extend(cuerda(82.4, 0.5, 0.0, 24_000, 48_000.0));
        let mut testigo = vec![1e-5; izq.len()];
        procesar(&mut pedal, &mut izq, &mut testigo, 64);
        testigo[23_900..].iter().map(|g| 20.0 * (g / 1e-5).log10()).collect()
    }

    #[test]
    fn atacar_fuerte_no_mueve_el_volumen_de_golpe() {
        for ataque in [3.0, 10.0, 30.0] {
            let salto = curva_al_atacar(ataque).windows(13).map(|w| (w[12] - w[0]).abs()).fold(0.0, f32::max);
            assert!(salto < 2.5, "ataque {ataque} ms: {salto:.1} dB en un cuarto de milisegundo");
        }
    }

    #[test]
    fn el_ataque_lento_deja_pasar_mas_pua() {
        let a_los_15_ms = |ataque| curva_al_atacar(ataque)[100 + 720];
        let (rapido, lento) = (a_los_15_ms(3.0), a_los_15_ms(50.0));
        assert!(lento > rapido + 2.0, "rápido {rapido:.1} dB, lento {lento:.1} dB");
    }

    #[test]
    fn ratio_uno_es_identidad() {
        comprobar_identidad(
            &mut Compresor::default(),
            &[("umbral_db", -30.0), ("ratio", 1.0), ("ganancia_db", 0.0)],
        );
    }

    #[test]
    fn la_mezcla_va_del_original_al_comprimido() {
        let entrada = cuerda(110.0, 0.5, 0.0, 24_000, 48_000.0);
        let pasar = |mezcla: Option<f32>| {
            let mut valores = TIPICO.to_vec();
            valores.extend(mezcla.map(|m| ("mezcla", m)));
            let mut pedal = Compresor::default();
            listo(&mut pedal, 48_000.0, &valores);
            let (mut izq, mut der) = (entrada.clone(), entrada.clone());
            procesar(&mut pedal, &mut izq, &mut der, 64);
            izq
        };
        let comprimido = pasar(None);
        assert_eq!(pasar(Some(1.0)), comprimido);
        assert_eq!(pasar(Some(0.0)), entrada);
        for ((m, seco), mojado) in pasar(Some(0.5)).iter().zip(&entrada).zip(&comprimido) {
            assert!((m - 0.5 * (seco + mojado)).abs() < 1e-6);
        }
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

