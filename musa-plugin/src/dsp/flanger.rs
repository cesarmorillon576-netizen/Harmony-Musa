use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use super::chorus::leer_interpolado;
use super::{valor, Pedal, Rampa};

const RETARDO_MINIMO_MS: f32 = 0.5;
const BARRIDO_MS: f32 = 7.5;

pub struct Flanger {
    fs: f32,
    lineas: [Vec<f32>; 2],
    escritura: usize,
    fase: f32,
    velocidad: f32,
    profundidad: Rampa,
    realimentacion: Rampa,
    mezcla: Rampa,
    entrada: Rampa,
}

impl Default for Flanger {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            lineas: [Vec::new(), Vec::new()],
            escritura: 0,
            fase: 0.0,
            velocidad: 0.3,
            profundidad: Rampa::nueva(30.0),
            realimentacion: Rampa::nueva(30.0),
            mezcla: Rampa::nueva(30.0),
            entrada: Rampa::nueva(15.0),
        }
    }
}

impl Pedal for Flanger {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        let largo = ((RETARDO_MINIMO_MS + BARRIDO_MS) / 1000.0 * frecuencia) as usize + 4;
        self.lineas = [vec![0.0; largo], vec![0.0; largo]];
        self.profundidad.preparar(frecuencia);
        self.realimentacion.preparar(frecuencia);
        self.mezcla.preparar(frecuencia);
        self.entrada.preparar(frecuencia);
        self.escritura = 0;
    }

    fn reiniciar(&mut self) {
        self.lineas.iter_mut().for_each(|l| l.fill(0.0));
        self.fase = 0.0;
        self.profundidad.saltar();
        self.realimentacion.saltar();
        self.mezcla.saltar();
        self.entrada.fijar(0.0);
        self.entrada.objetivo(1.0);
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.velocidad = valor(valores, "velocidad_hz", 0.3);
        self.profundidad
            .objetivo(valor(valores, "profundidad", 0.7).clamp(0.0, 1.0));
        self.realimentacion
            .objetivo(valor(valores, "realimentacion", 0.5).clamp(0.0, 0.9));
        self.mezcla
            .objetivo(valor(valores, "mezcla", 0.5).clamp(0.0, 1.0));
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let ms_a_muestras = self.fs / 1000.0;
        let largo = self.lineas[0].len();
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let profundidad = self.profundidad.siguiente();
            let realimentacion = self.realimentacion.siguiente();
            let mezcla = self.mezcla.siguiente();
            let entrada = self.entrada.siguiente();
            for (canal, muestra) in [l, r].into_iter().enumerate() {
                let lfo = 0.5 + 0.5 * (self.fase * TAU + canal as f32 * FRAC_PI_2).sin();
                let retardo = (RETARDO_MINIMO_MS + BARRIDO_MS * profundidad * lfo) * ms_a_muestras;
                let mojado = leer_interpolado(&self.lineas[canal], self.escritura, retardo.max(1.0));
                self.lineas[canal][self.escritura] = *muestra * entrada + (realimentacion * mojado).tanh();
                *muestra += (mojado - *muestra) * mezcla;
            }
            self.escritura = (self.escritura + 1) % largo;
            self.fase = (self.fase + self.velocidad / self.fs).fract();
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.fase, 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const TIPICO: &[(&str, f32)] = &[("velocidad_hz", 0.3), ("profundidad", 0.7), ("realimentacion", 0.5), ("mezcla", 0.5)];

    #[test]
    fn mezcla_cero_es_identidad() {
        comprobar_identidad(
            &mut Flanger::default(),
            &[("velocidad_hz", 1.0), ("profundidad", 1.0), ("realimentacion", 0.9), ("mezcla", 0.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(&mut Flanger::default(), TIPICO);
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Flanger::default(), TIPICO);
    }

    #[test]
    fn flanger_modifica_la_senal() {
        let fs = 48_000.0;
        let mut pedal = Flanger::default();
        listo(&mut pedal, fs, TIPICO);
        let original = ruido(9600, 7);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let diferencia: f32 = izq.iter().zip(&original).map(|(a, b)| (a - b).abs()).sum();
        assert!(diferencia > 10.0);
        assert_ne!(izq, der);
    }

    #[test]
    fn realimentacion_maxima_acotada() {
        let fs = 48_000.0;
        let mut pedal = Flanger::default();
        listo(
            &mut pedal,
            fs,
            &[("velocidad_hz", 0.1), ("profundidad", 1.0), ("realimentacion", 0.9), ("mezcla", 1.0)],
        );
        let (mut izq, mut der) = (ruido(fs as usize * 5, 3), ruido(fs as usize * 5, 4));
        procesar(&mut pedal, &mut izq, &mut der, 256);
        assert!(
            izq.iter().chain(&der).all(|x| x.is_finite() && x.abs() < 4.0),
            "pico {}",
            pico(&izq)
        );
    }
}
