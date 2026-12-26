use std::collections::BTreeMap;

use std::f32::consts::TAU;

use super::{valor, Pedal};

const HISTERESIS_DB: f32 = 6.0;
const ATAQUE_MS: f32 = 1.0;
const SOSTEN_MS: f32 = 15.0;
const DETECTOR_MS: f32 = 20.0;
const PISO: f32 = 1e-4;
const CADA: usize = 16;
const CRUCE_HZ: f32 = 3_000.0;
const DETECTOR_AGUDOS_MS: f32 = 8.0;
const MARGEN_AGUDOS_DB: f32 = 12.0;
const TRANSICION_AGUDOS_DB: f32 = 12.0;
const REDUCCION_MAXIMA_DB: f32 = 24.0;
const ATAQUE_AGUDOS_MS: f32 = 3.0;
const RELEASE_AGUDOS_MS: f32 = 60.0;
const MARGEN_PISO_DB: f32 = 12.0;
const SUBIDA_MAXIMA_DB: f32 = 15.0;
const DERIVA_PISO_DB_POR_S: f32 = 1.0;
const APRENDIZAJE_PISO_MS: f32 = 300.0;
const PISO_MINIMO: f32 = 1e-12;
const CALENTAMIENTO_DETECTOR: f32 = 3.0;

pub struct Puerta {
    fs: f32,
    umbral_db: f32,
    release_ms: f32,
    envolvente: f32,
    cuadratico: f32,
    ganancia: f32,
    abierta: bool,
    sosten: usize,
    coef_detector: f32,
    coef_ataque: f32,
    coef_release: f32,
    antisiseo: f32,
    cruce: [[f32; 2]; 2],
    coef_cruce: f32,
    cuadratico_agudos: f32,
    ganancia_agudos: f32,
    objetivo_agudos: f32,
    coef_detector_agudos: f32,
    coef_ataque_agudos: f32,
    coef_release_agudos: f32,
    contador: usize,
    piso: f32,
    piso_conocido: bool,
    muestras_vistas: usize,
    coef_deriva_piso: f32,
    coef_aprendizaje_piso: f32,
    abrir: f32,
    cerrar: f32,
}

impl Default for Puerta {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            umbral_db: -60.0,
            release_ms: 80.0,
            envolvente: 0.0,
            cuadratico: 0.0,
            ganancia: 1.0,
            abierta: true,
            sosten: 0,
            coef_detector: 0.0,
            coef_ataque: 0.0,
            coef_release: 0.0,
            antisiseo: 0.0,
            cruce: [[0.0; 2]; 2],
            coef_cruce: 1.0,
            cuadratico_agudos: 0.0,
            ganancia_agudos: 1.0,
            objetivo_agudos: 1.0,
            coef_detector_agudos: 0.0,
            coef_ataque_agudos: 0.0,
            coef_release_agudos: 0.0,
            contador: 0,
            piso: 1.0,
            piso_conocido: false,
            muestras_vistas: 0,
            coef_deriva_piso: 1.0,
            coef_aprendizaje_piso: 0.0,
            abrir: 0.0,
            cerrar: 0.0,
        }
    }
}

fn coeficiente(ms: f32, fs: f32) -> f32 {
    (-1.0 / (ms.max(0.1) / 1000.0 * fs)).exp()
}

impl Puerta {
    fn calcular(&mut self) {
        self.coef_detector = coeficiente(DETECTOR_MS, self.fs);
        self.coef_ataque = coeficiente(ATAQUE_MS, self.fs);
        self.coef_release = coeficiente(self.release_ms, self.fs);
        self.coef_cruce = 1.0 - (-TAU * CRUCE_HZ / self.fs).exp();
        self.coef_detector_agudos = coeficiente(DETECTOR_AGUDOS_MS, self.fs);
        self.coef_ataque_agudos = coeficiente(ATAQUE_AGUDOS_MS, self.fs);
        self.coef_release_agudos = coeficiente(RELEASE_AGUDOS_MS, self.fs);
        self.coef_deriva_piso = 10f32.powf(DERIVA_PISO_DB_POR_S / 10.0 / self.fs);
        self.coef_aprendizaje_piso = coeficiente(APRENDIZAJE_PISO_MS, self.fs);
        self.actualizar_umbrales();
    }

    fn umbral_efectivo_db(&self) -> f32 {
        let piso_db = 10.0 * self.piso.max(PISO_MINIMO).log10();
        (piso_db + MARGEN_PISO_DB).clamp(self.umbral_db, self.umbral_db + SUBIDA_MAXIMA_DB)
    }

    fn actualizar_umbrales(&mut self) {
        let umbral = self.umbral_efectivo_db();
        self.abrir = 10f32.powf(umbral / 20.0);
        self.cerrar = 10f32.powf((umbral - HISTERESIS_DB) / 20.0);
    }
}

impl Puerta {
    fn separar(&mut self, canal: usize, x: f32) -> (f32, f32) {
        let [a, b] = &mut self.cruce[canal];
        *a += self.coef_cruce * (x - *a);
        *b += self.coef_cruce * (*a - *b);
        (*b, x - *b)
    }

    fn actualizar_objetivo_agudos(&mut self) {
        if self.antisiseo <= 0.0 {
            self.objetivo_agudos = 1.0;
            return;
        }
        let nivel_db = 10.0 * self.cuadratico_agudos.max(1e-12).log10();
        let umbral_db = self.umbral_efectivo_db() + MARGEN_AGUDOS_DB;
        let apertura = ((nivel_db - umbral_db) / TRANSICION_AGUDOS_DB).clamp(0.0, 1.0);
        let reduccion_db = (1.0 - apertura) * self.antisiseo * REDUCCION_MAXIMA_DB;
        self.objetivo_agudos = 10f32.powf(-reduccion_db / 20.0);
    }

    fn ganancia_agudos(&mut self) -> f32 {
        let coef = if self.objetivo_agudos > self.ganancia_agudos {
            self.coef_ataque_agudos
        } else {
            self.coef_release_agudos
        };
        self.ganancia_agudos =
            self.objetivo_agudos + coef * (self.ganancia_agudos - self.objetivo_agudos);
        self.ganancia_agudos
    }
}

impl Pedal for Puerta {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.calcular();
    }

    fn reiniciar(&mut self) {
        self.envolvente = 0.0;
        self.cuadratico = 0.0;
        self.ganancia = 1.0;
        self.abierta = false;
        self.sosten = (SOSTEN_MS / 1000.0 * self.fs) as usize;
        self.cruce = [[0.0; 2]; 2];
        self.cuadratico_agudos = 0.0;
        self.ganancia_agudos = 1.0;
        self.objetivo_agudos = 1.0;
        self.contador = 0;
        self.piso = 1.0;
        self.piso_conocido = false;
        self.muestras_vistas = 0;
        self.actualizar_umbrales();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.umbral_db = valor(valores, "umbral_db", -65.0);
        self.release_ms = valor(valores, "release_ms", 150.0);
        self.antisiseo = valor(valores, "antisiseo", 0.0).clamp(0.0, 1.0);
        self.calcular();
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let sosten_total = (SOSTEN_MS / 1000.0 * self.fs) as usize;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let cuadrado = 0.5 * (*l * *l + *r * *r);
            self.cuadratico = cuadrado + self.coef_detector * (self.cuadratico - cuadrado);
            self.envolvente = self.cuadratico.sqrt();
            self.muestras_vistas = self.muestras_vistas.saturating_add(1);
            let detector_listo = self.muestras_vistas
                >= (CALENTAMIENTO_DETECTOR * DETECTOR_MS / 1000.0 * self.fs) as usize;
            if self.abierta {
                self.piso *= self.coef_deriva_piso;
            } else if detector_listo && !self.piso_conocido {
                self.piso = self.cuadratico;
                self.piso_conocido = true;
            } else if detector_listo {
                self.piso =
                    self.cuadratico + self.coef_aprendizaje_piso * (self.piso - self.cuadratico);
            }
            if self.envolvente >= self.abrir {
                if !self.abierta && !self.piso_conocido {
                    self.piso = 10f32.powf((self.umbral_db - MARGEN_PISO_DB) / 10.0);
                }
                self.abierta = true;
                self.sosten = sosten_total;
            } else if self.envolvente < self.cerrar {
                if self.sosten > 0 {
                    self.sosten -= 1;
                } else {
                    self.abierta = false;
                }
            }
            let (objetivo, coef) = if self.abierta {
                (1.0, self.coef_ataque)
            } else {
                (0.0, self.coef_release)
            };
            self.ganancia = objetivo + coef * (self.ganancia - objetivo);
            if !self.abierta && self.ganancia < PISO {
                self.ganancia = 0.0;
            }
            let (graves_l, agudos_l) = self.separar(0, *l);
            let (graves_r, agudos_r) = self.separar(1, *r);
            let cuadrado_agudos = 0.5 * (agudos_l * agudos_l + agudos_r * agudos_r);
            self.cuadratico_agudos = cuadrado_agudos
                + self.coef_detector_agudos * (self.cuadratico_agudos - cuadrado_agudos);
            if self.contador == 0 {
                self.actualizar_umbrales();
                self.actualizar_objetivo_agudos();
            }
            self.contador = (self.contador + 1) % CADA;
            let agudos = self.ganancia_agudos();
            *l = (graves_l + agudos_l * agudos) * self.ganancia;
            *r = (graves_r + agudos_r * agudos) * self.ganancia;
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.ganancia, 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const FS: f32 = 48_000.0;

    #[test]
    fn umbral_minimo_es_identidad() {
        comprobar_identidad(
            &mut Puerta::default(),
            &[("umbral_db", -100.0), ("release_ms", 80.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(
            &mut Puerta::default(),
            &[("umbral_db", -20.0), ("release_ms", 50.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(
            &mut Puerta::default(),
            &[("umbral_db", -50.0), ("release_ms", 80.0)],
        );
    }

    #[test]
    fn senal_fuerte_pasa() {
        let mut pedal = Puerta::default();
        listo(
            &mut pedal,
            FS,
            &[("umbral_db", -40.0), ("release_ms", 80.0)],
        );
        let original = seno(220.0, 0.3, 9600, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let pico_final = pico(&izq[4800..]);
        assert!((pico_final - 0.3).abs() < 0.01, "pico {pico_final}");
    }

    #[test]
    fn zumbido_debajo_del_umbral_se_calla() {
        let mut pedal = Puerta::default();
        listo(
            &mut pedal,
            FS,
            &[("umbral_db", -40.0), ("release_ms", 50.0)],
        );
        let original = seno(60.0, 0.001, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        assert!(pico(&izq[12_000..]) < 1e-5, "el zumbido sigue sonando");
    }

    #[test]
    fn cerrar_no_produce_clicks() {
        let mut pedal = Puerta::default();
        listo(
            &mut pedal,
            FS,
            &[("umbral_db", -40.0), ("release_ms", 60.0)],
        );
        let mut izq = seno(220.0, 0.3, 36_000, FS);
        for x in izq[9_600..].iter_mut() {
            *x *= 0.002;
        }
        let mut der = izq.clone();
        procesar(&mut pedal, &mut izq, &mut der, 64);
        assert!(
            salto_maximo(&izq[9_600..]) < 0.01,
            "salto {}",
            salto_maximo(&izq[9_600..])
        );
        assert!(pico(&izq[30_000..]) < 1e-4);
    }

    fn agudos(senal: &[f32]) -> f32 {
        senal.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>()
    }

    fn con_siseo(nivel_db: f32) -> Vec<f32> {
        let tono = seno(200.0, 10f32.powf(nivel_db / 20.0), 48_000, FS);
        let siseo = ruido(48_000, 21);
        tono.iter()
            .zip(&siseo)
            .map(|(t, r)| t + r * 0.002)
            .collect()
    }

    fn pasar(pares: &[(&str, f32)], senal: &[f32]) -> Vec<f32> {
        let mut pedal = Puerta::default();
        listo(&mut pedal, FS, pares);
        let (mut izq, mut der) = (senal.to_vec(), senal.to_vec());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        izq[24_000..].to_vec()
    }

    #[test]
    fn ruido_por_encima_del_umbral_termina_callado() {
        let ruido: Vec<f32> = ruido(48_000 * 6, 9)
            .iter()
            .map(|r| r * 10f32.powf(-52.0 / 20.0) / 0.577)
            .collect();
        let mut senal = ruido.clone();
        for (i, n) in seno(196.0, 10f32.powf(-30.0 / 20.0), 48_000, FS)
            .iter()
            .enumerate()
        {
            senal[48_000 * 4 + i] += n;
        }
        let mut pedal = Puerta::default();
        listo(
            &mut pedal,
            FS,
            &[("umbral_db", -60.0), ("release_ms", 150.0)],
        );
        let (mut izq, mut der) = (senal.clone(), senal.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let tarde = rms_db(&izq[48_000 * 3..48_000 * 4 - 2_000]);
        assert!(
            tarde < -80.0,
            "a los 3 s el ruido sigue pasando a {tarde:.1} dB"
        );
        let nota = rms_db(&izq[48_000 * 4 + 10_000..48_000 * 5 - 5_000]);
        assert!(nota > -34.0, "la nota no pasa: {nota:.1} dB");
    }

    #[test]
    fn el_ruido_de_fondo_no_mantiene_abierta_la_puerta() {
        let ruido_db = -62.0;
        let ruido: Vec<f32> = ruido(48_000 * 4, 5)
            .iter()
            .map(|r| r * 10f32.powf(ruido_db / 20.0) / 0.577)
            .collect();
        let nota = seno(196.0, 10f32.powf(-37.0 / 20.0), 48_000, FS);
        let mut senal = ruido.clone();
        for (i, n) in nota.iter().enumerate() {
            senal[48_000 + i] += n;
        }
        let mut pedal = Puerta::default();
        listo(
            &mut pedal,
            FS,
            &[("umbral_db", -60.0), ("release_ms", 150.0)],
        );
        let (mut izq, mut der) = (senal.clone(), senal.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let antes = rms_db(&izq[24_000..47_000]);
        let durante = rms_db(&izq[60_000..90_000]);
        let despues = rms_db(&izq[120_000..190_000]);
        assert!(antes < -90.0, "ruido antes de la nota pasa a {antes:.1} dB");
        assert!(durante > -40.0, "la nota no pasa: {durante:.1} dB");
        assert!(despues < -90.0, "ruido tras la nota pasa a {despues:.1} dB");
    }

    #[test]
    fn antisiseo_reduce_siseo_en_notas_suaves() {
        let senal = con_siseo(-38.0);
        let sin = pasar(&[("umbral_db", -60.0), ("antisiseo", 0.0)], &senal);
        let con = pasar(&[("umbral_db", -60.0), ("antisiseo", 1.0)], &senal);
        let reduccion_db = 10.0 * (agudos(&sin) / agudos(&con)).log10();
        assert!(reduccion_db > 6.0, "solo bajó {reduccion_db} dB de siseo");
        let tono = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>();
        let perdida_db = 10.0 * (tono(&sin) / tono(&con)).log10();
        assert!(perdida_db < 1.5, "la nota perdió {perdida_db} dB");
    }

    #[test]
    fn antisiseo_conserva_brillo_al_tocar_fuerte() {
        let senal = seno(5_000.0, 0.4, 48_000, FS);
        let sin = pasar(&[("umbral_db", -60.0), ("antisiseo", 0.0)], &senal);
        let con = pasar(&[("umbral_db", -60.0), ("antisiseo", 1.0)], &senal);
        let perdida_db = 20.0 * (pico(&sin) / pico(&con)).log10();
        assert!(perdida_db < 2.0, "perdió {perdida_db} dB de brillo");
    }

    #[test]
    fn antisiseo_estable_y_sin_asignaciones() {
        let pares = [
            ("umbral_db", -50.0),
            ("release_ms", 80.0),
            ("antisiseo", 1.0),
        ];
        comprobar_estable(&mut Puerta::default(), &pares);
        comprobar_sin_asignaciones(&mut Puerta::default(), &pares);
    }

    #[test]
    fn siseo_con_picos_altos_se_calla() {
        let escala = 10f32.powf(-57.0 / 20.0);
        let fuentes: Vec<Vec<f32>> = (0..12).map(|k| ruido(48_000, 100 + k)).collect();
        let siseo: Vec<f32> = (0..48_000)
            .map(|i| escala * fuentes.iter().map(|f| f[i]).sum::<f32>() / 2.0)
            .collect();
        let pico_db = 20.0 * pico(&siseo).log10();
        assert!(
            pico_db > -50.0,
            "el ruido de prueba debe tener picos sobre el umbral: {pico_db}"
        );
        let salida = pasar(&[("umbral_db", -50.0), ("release_ms", 150.0)], &siseo);
        assert!(
            pico(&salida[12_000..]) < 1e-4,
            "la puerta deja pasar el siseo"
        );
    }

    #[test]
    fn nota_que_se_apaga_no_se_corta_antes_de_tiempo() {
        let n = 48_000 * 2;
        let nota: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / FS;
                let decae = 10f32.powf((-12.0 - 20.0 * t) / 20.0);
                decae * (std::f32::consts::TAU * 196.0 * t).sin()
            })
            .collect();
        let mut pedal = Puerta::default();
        listo(
            &mut pedal,
            FS,
            &[("umbral_db", -50.0), ("release_ms", 150.0)],
        );
        let (mut izq, mut der) = (nota.clone(), nota.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let hasta = (1.5 * FS) as usize;
        let perdida_db =
            20.0 * (pico(&nota[hasta - 2400..hasta]) / pico(&izq[hasta - 2400..hasta])).log10();
        assert!(
            perdida_db < 1.0,
            "a 1.5 s (nota en -42 dB) la puerta ya la cortó: {perdida_db} dB"
        );
    }

    #[test]
    fn la_primera_nota_suave_no_se_pierde() {
        for silencio in [12_000, 48_000] {
            let nota = cuerda(110.0, 0.5, 0.0, 24_000, FS);
            let tope = pico(&nota);
            let nota: Vec<f32> = nota.iter().map(|x| x * 0.00316 / tope).collect();
            let mut senal = vec![0.0; silencio];
            senal.extend_from_slice(&nota);
            let mut pedal = Puerta::default();
            listo(&mut pedal, FS, &[("umbral_db", -65.0), ("release_ms", 150.0)]);
            let (mut izq, mut der) = (senal.clone(), senal);
            procesar(&mut pedal, &mut izq, &mut der, 256);
            let perdida = rms_db(&nota) - rms_db(&izq[silencio..]);
            assert!(perdida < 1.5, "tras {silencio} muestras perdió {perdida:.1} dB");
        }
    }
}
