use std::collections::BTreeMap;
use std::f32::consts::TAU;

use super::biquad::{Biquad, Forma};
use super::{db_a_ganancia, valor, Pedal, Rampa};

const BOCINA_MINIMA_HZ: f32 = 2_000.0;
const BOCINA_MAXIMA_HZ: f32 = 7_000.0;
const Q_BOCINA: f32 = std::f32::consts::FRAC_1_SQRT_2;
const ASIMETRIA: f32 = 0.12;
const NIVEL_SALIDA: f32 = 0.35;
const SOBREMUESTREO: usize = 2;
const Q_ANTIALIAS: [f32; 3] = [0.52, 0.71, 1.93];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caracter {
    Boost,
    Overdrive,
    Distorsion,
}

impl Caracter {
    fn desde(valor: f32) -> Self {
        match valor.round() as i32 {
            i32::MIN..=0 => Caracter::Boost,
            1 => Caracter::Overdrive,
            _ => Caracter::Distorsion,
        }
    }

    fn ganancia_interna_db(self) -> f32 {
        match self {
            Caracter::Boost => 0.0,
            Caracter::Overdrive => 12.0,
            Caracter::Distorsion => 24.0,
        }
    }

    fn corte_previo_hz(self) -> f32 {
        match self {
            Caracter::Boost => 40.0,
            Caracter::Overdrive => 90.0,
            Caracter::Distorsion => 160.0,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct TanhSuave {
    previo: f64,
}

fn integral_tanh(x: f64) -> f64 {
    let magnitud = x.abs();
    magnitud + (-2.0 * magnitud).exp().ln_1p() - std::f64::consts::LN_2
}

impl TanhSuave {
    fn procesar(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let anterior = self.previo;
        self.previo = x;
        let diferencia = x - anterior;
        let salida = if diferencia.abs() < 1e-5 {
            (0.5 * (x + anterior)).tanh()
        } else {
            (integral_tanh(x) - integral_tanh(anterior)) / diferencia
        };
        salida as f32
    }
}

#[derive(Default, Clone, Copy)]
struct PasaAltos {
    salida: f32,
    previo: f32,
}

impl PasaAltos {
    fn procesar(&mut self, x: f32, coef: f32) -> f32 {
        self.salida = coef * (self.salida + x - self.previo);
        self.previo = x;
        self.salida
    }
}

fn coef_pasa_altos(hz: f32, fs: f32) -> f32 {
    1.0 / (1.0 + TAU * hz / fs)
}

pub struct Overdrive {
    fs: f32,
    ganancia: Rampa,
    mezcla: Rampa,
    tono: f32,
    caracter: Caracter,
    previo: [PasaAltos; 2],
    posterior: [PasaAltos; 2],
    coef_previo: f32,
    coef_posterior: f32,
    empuje_medios: [Biquad; 2],
    recorte_medios: [Biquad; 2],
    bocina: [[Biquad; 2]; 2],
    subida: [[Biquad; 3]; 2],
    bajada: [[Biquad; 3]; 2],
    etapas: [[TanhSuave; 3]; 2],
}

impl Default for Overdrive {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            ganancia: Rampa::nueva(40.0),
            mezcla: Rampa::nueva(30.0),
            tono: 0.5,
            caracter: Caracter::Overdrive,
            previo: [PasaAltos::default(); 2],
            posterior: [PasaAltos::default(); 2],
            coef_previo: 0.0,
            coef_posterior: 0.0,
            empuje_medios: [Biquad::default(); 2],
            recorte_medios: [Biquad::default(); 2],
            bocina: [[Biquad::default(); 2]; 2],
            subida: [[Biquad::default(); 3]; 2],
            bajada: [[Biquad::default(); 3]; 2],
            etapas: [[TanhSuave::default(); 3]; 2],
        }
    }
}

impl Overdrive {
    fn fs_interna(&self) -> f32 {
        self.fs * SOBREMUESTREO as f32
    }

    fn configurar(&mut self) {
        let fs = self.fs_interna();
        let corte = BOCINA_MINIMA_HZ
            * (BOCINA_MAXIMA_HZ / BOCINA_MINIMA_HZ).powf(self.tono.clamp(0.0, 1.0));
        let corte = corte.min(self.fs * 0.45);
        for canal in &mut self.bocina {
            for filtro in canal.iter_mut() {
                filtro.configurar(Forma::PasaBajos(Q_BOCINA), corte, fs, 0.0);
            }
        }
        for filtro in &mut self.empuje_medios {
            filtro.configurar(Forma::Campana(0.8), 900.0, fs, 9.0);
        }
        for filtro in &mut self.recorte_medios {
            filtro.configurar(Forma::Campana(0.7), 650.0, fs, -7.0);
        }
        let banda = self.fs * 0.45;
        for canal in self.subida.iter_mut().chain(self.bajada.iter_mut()) {
            for (filtro, q) in canal.iter_mut().zip(Q_ANTIALIAS) {
                filtro.configurar(Forma::PasaBajos(q), banda, fs, 0.0);
            }
        }
        self.coef_previo = coef_pasa_altos(self.caracter.corte_previo_hz(), fs);
        self.coef_posterior = coef_pasa_altos(120.0, fs);
    }

    fn saturar_sobremuestreado(&mut self, canal: usize, x: f32, ganancia: f32) -> f32 {
        let mut salida = 0.0;
        for k in 0..SOBREMUESTREO {
            let entrada = if k == 0 {
                x * SOBREMUESTREO as f32
            } else {
                0.0
            };
            let subida = self.subida[canal]
                .iter_mut()
                .fold(entrada, |s, f| f.procesar(s));
            let saturado = self.saturar(canal, subida, ganancia);
            salida = self.bajada[canal]
                .iter_mut()
                .fold(saturado, |s, f| f.procesar(s));
        }
        salida
    }

    fn saturar(&mut self, canal: usize, x: f32, ganancia: f32) -> f32 {
        let desplazamiento = ASIMETRIA.tanh();
        let filtrado = self.previo[canal].procesar(x, self.coef_previo);
        let [e1, e2, e3] = &mut self.etapas[canal];
        match self.caracter {
            Caracter::Boost => e1.procesar(ganancia * filtrado),
            Caracter::Overdrive => {
                let primera = e1.procesar(ganancia * filtrado + ASIMETRIA) - desplazamiento;
                let segunda = e2.procesar(1.5 * primera);
                self.bocina[canal]
                    .iter_mut()
                    .fold(segunda * NIVEL_SALIDA, |s, f| f.procesar(s))
            }
            Caracter::Distorsion => {
                let empujado = self.empuje_medios[canal].procesar(filtrado);
                let primera = e1.procesar(ganancia * empujado + ASIMETRIA) - desplazamiento;
                let segunda = e2.procesar(3.0 * primera);
                let tercera = e3.procesar(2.0 * segunda);
                let apretado = self.posterior[canal].procesar(tercera, self.coef_posterior);
                let esculpido = self.recorte_medios[canal].procesar(apretado);
                self.bocina[canal]
                    .iter_mut()
                    .fold(esculpido * NIVEL_SALIDA, |s, f| f.procesar(s))
            }
        }
    }
}

impl Pedal for Overdrive {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.ganancia.preparar(frecuencia);
        self.mezcla.preparar(frecuencia);
        self.configurar();
    }

    fn reiniciar(&mut self) {
        self.previo = [PasaAltos::default(); 2];
        self.posterior = [PasaAltos::default(); 2];
        self.empuje_medios.iter_mut().for_each(Biquad::reiniciar);
        self.recorte_medios.iter_mut().for_each(Biquad::reiniciar);
        self.bocina.iter_mut().flatten().for_each(Biquad::reiniciar);
        self.subida.iter_mut().flatten().for_each(Biquad::reiniciar);
        self.etapas = [[TanhSuave::default(); 3]; 2];
        self.bajada.iter_mut().flatten().for_each(Biquad::reiniciar);
        self.ganancia.saltar();
        self.mezcla.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.caracter = Caracter::desde(valor(valores, "modo", 1.0));
        let ganancia_db = valor(valores, "ganancia_db", 18.0).clamp(0.0, 45.0)
            + self.caracter.ganancia_interna_db();
        self.ganancia.objetivo(db_a_ganancia(ganancia_db));
        self.mezcla
            .objetivo(valor(valores, "mezcla", 1.0).clamp(0.0, 1.0));
        self.tono = valor(valores, "tono", 0.5);
        self.configurar();
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let ganancia = self.ganancia.siguiente();
            let mezcla = self.mezcla.siguiente();
            for (canal, muestra) in [l, r].into_iter().enumerate() {
                let x = *muestra;
                let mojado = self.saturar_sobremuestreado(canal, x, ganancia);
                *muestra = x + (mojado - x) * mezcla;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const FS: f32 = 48_000.0;
    const TIPICO: &[(&str, f32)] = &[("ganancia_db", 24.0), ("tono", 0.5), ("mezcla", 1.0)];

    fn magnitud(senal: &[f32], frecuencia: f32) -> f32 {
        let w = std::f32::consts::TAU * frecuencia / FS;
        let (re, im) = senal
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(re, im), (n, x)| {
                (re + x * (w * n as f32).cos(), im - x * (w * n as f32).sin())
            });
        (re * re + im * im).sqrt()
    }

    fn distorsion(senal: &[f32], fundamental: f32) -> f32 {
        let base = magnitud(senal, fundamental);
        let armonicos: f32 = (2..=6)
            .map(|k| magnitud(senal, fundamental * k as f32).powi(2))
            .sum();
        armonicos.sqrt() / base
    }

    fn rms(senal: &[f32]) -> f32 {
        (energia(senal) / senal.len() as f32).sqrt()
    }

    #[test]
    fn mezcla_cero_es_identidad() {
        comprobar_identidad(
            &mut Overdrive::default(),
            &[("ganancia_db", 30.0), ("tono", 0.5), ("mezcla", 0.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(
            &mut Overdrive::default(),
            &[("ganancia_db", 40.0), ("tono", 1.0), ("mezcla", 1.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Overdrive::default(), TIPICO);
    }

    #[test]
    fn overdrive_satura() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[("ganancia_db", 30.0), ("tono", 0.7), ("mezcla", 1.0)],
        );
        let original = seno(196.0, 0.5, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let cola = &izq[12_000..];
        let factor_cresta = pico(cola) / rms(cola);
        assert!(factor_cresta < 1.3, "no satura: cresta {factor_cresta}");
        assert!(pico(cola) < 1.0);
    }

    #[test]
    fn nivel_parecido_al_original() {
        let mut pedal = Overdrive::default();
        listo(&mut pedal, FS, TIPICO);
        let original = seno(196.0, 0.3, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let relacion_db = 20.0 * (rms(&izq[12_000..]) / rms(&original[12_000..])).log10();
        assert!(
            relacion_db.abs() < 6.0,
            "cambia el volumen {relacion_db} dB"
        );
    }

    #[test]
    fn filtro_de_bocina_corta_agudos_asperos() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[("ganancia_db", 0.0), ("tono", 0.5), ("mezcla", 1.0)],
        );
        let original = seno(12_000.0, 0.01, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        assert!(
            pico(&izq[12_000..]) < 0.01 * 0.25,
            "12 kHz pasa casi completo"
        );
    }

    #[test]
    fn se_nota_con_guitarra_directa() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[("ganancia_db", 18.0), ("tono", 0.6), ("mezcla", 1.0)],
        );
        let original = seno(196.0, 0.1, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let cola = &izq[12_000..];
        let thd = distorsion(cola, 196.0);
        assert!(thd > 0.15, "casi no distorsiona: THD {thd}");
        let relacion_db = 20.0 * (rms(cola) / rms(&original[12_000..])).log10();
        assert!(
            relacion_db > 3.0,
            "queda más bajo que el limpio: {relacion_db} dB"
        );
    }

    fn procesar_seno(pares: &[(&str, f32)], frecuencia: f32, amplitud: f32) -> Vec<f32> {
        let mut pedal = Overdrive::default();
        listo(&mut pedal, FS, pares);
        let original = seno(frecuencia, amplitud, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original);
        procesar(&mut pedal, &mut izq, &mut der, 64);
        izq[12_000..].to_vec()
    }

    #[test]
    fn modo_boost_casi_limpio_y_mas_fuerte() {
        let salida = procesar_seno(
            &[
                ("ganancia_db", 8.0),
                ("tono", 0.7),
                ("mezcla", 1.0),
                ("modo", 0.0),
            ],
            196.0,
            0.1,
        );
        let thd = distorsion(&salida, 196.0);
        assert!(thd < 0.05, "el boost distorsiona demasiado: {thd}");
        let relacion_db = 20.0 * (rms(&salida) / (0.1 / 2f32.sqrt())).log10();
        assert!(
            relacion_db > 4.0,
            "el boost no sube el volumen: {relacion_db} dB"
        );
    }

    #[test]
    fn modo_distorsion_comprime_mas_que_overdrive() {
        let rango = |modo: f32| {
            let pares = |_: ()| {
                [
                    ("ganancia_db", 20.0),
                    ("tono", 0.6),
                    ("mezcla", 1.0),
                    ("modo", modo),
                ]
            };
            let fuerte = rms(&procesar_seno(&pares(()), 196.0, 0.1));
            let suave = rms(&procesar_seno(&pares(()), 196.0, 0.01));
            20.0 * (fuerte / suave).log10()
        };
        let (od, dist) = (rango(1.0), rango(2.0));
        assert!(
            dist < od - 3.0,
            "rango dinámico: overdrive {od} dB, distorsión {dist} dB"
        );
    }

    #[test]
    fn modo_distorsion_es_tight_en_graves() {
        let base = [("ganancia_db", 30.0), ("tono", 0.6), ("mezcla", 1.0)];
        let od = procesar_seno(&[base[0], base[1], base[2], ("modo", 1.0)], 70.0, 0.1);
        let dist = procesar_seno(&[base[0], base[1], base[2], ("modo", 2.0)], 70.0, 0.1);
        assert!(
            magnitud(&dist, 70.0) < magnitud(&od, 70.0) * 0.7,
            "los graves no se aprietan"
        );
    }

    #[test]
    fn la_saturacion_no_mete_ruido_en_los_picos() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[
                ("ganancia_db", 45.0),
                ("tono", 1.0),
                ("mezcla", 1.0),
                ("modo", 0.0),
            ],
        );
        let original = seno(50.0, 0.5, 48_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let meseta: Vec<f32> = izq[24_000..]
            .windows(2)
            .filter(|w| w[0].abs() > 0.999 && w[1].abs() > 0.999)
            .map(|w| (w[1] - w[0]).abs())
            .collect();
        assert!(meseta.len() > 1000);
        let peor = meseta.iter().cloned().fold(0.0, f32::max);
        assert!(peor < 1e-3, "salto de {peor} en la meseta");
    }

    #[test]
    fn el_sobremuestreo_evita_aliasing() {
        let salida = procesar_seno(
            &[
                ("ganancia_db", 40.0),
                ("tono", 1.0),
                ("mezcla", 1.0),
                ("modo", 2.0),
            ],
            5_000.0,
            0.3,
        );
        let fundamental = magnitud(&salida, 5_000.0);
        for alias in [3_000.0, 8_000.0] {
            let relacion_db = 20.0 * (magnitud(&salida, alias) / fundamental).log10();
            assert!(
                relacion_db < -40.0,
                "alias en {alias} Hz a {relacion_db:.1} dB"
            );
        }
    }

    #[test]
    fn modo_distorsion_estable_y_sin_asignaciones() {
        let pares = [
            ("ganancia_db", 45.0),
            ("tono", 1.0),
            ("mezcla", 1.0),
            ("modo", 2.0),
        ];
        comprobar_estable(&mut Overdrive::default(), &pares);
        comprobar_sin_asignaciones(&mut Overdrive::default(), &pares);
    }
}
