use std::collections::BTreeMap;
use std::f32::consts::TAU;

use super::{valor, Pedal, Rampa};

const SUAVIZADO_CUADRADA_MS: f32 = 4.0;

pub struct Tremolo {
    fs: f32,
    fase: f32,
    velocidad: f32,
    profundidad: Rampa,
    forma: Rampa,
    borde: Rampa,
    volumen: f32,
}

impl Default for Tremolo {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            fase: 0.0,
            velocidad: 5.0,
            profundidad: Rampa::nueva(30.0),
            forma: Rampa::nueva(30.0),
            borde: Rampa::nueva(SUAVIZADO_CUADRADA_MS),
            volumen: 1.0,
        }
    }
}

impl Pedal for Tremolo {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.profundidad.preparar(frecuencia);
        self.borde.preparar(frecuencia);
        self.forma.preparar(frecuencia);
    }

    fn reiniciar(&mut self) {
        self.fase = 0.0;
        self.profundidad.saltar();
        self.borde.fijar(1.0);
        self.forma.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.velocidad = valor(valores, "velocidad_hz", 5.0).max(0.01);
        self.profundidad
            .objetivo(valor(valores, "profundidad", 0.6).clamp(0.0, 1.0));
        self.forma.objetivo(if valor(valores, "forma", 0.0) >= 0.5 { 1.0 } else { 0.0 });
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let profundidad = self.profundidad.siguiente();
            self.borde.objetivo(if self.fase < 0.5 { 1.0 } else { 0.0 });
            let cuadrada = 1.0 - self.borde.siguiente();
            let seno = 0.5 - 0.5 * (TAU * self.fase).cos();
            let onda = seno + (cuadrada - seno) * self.forma.siguiente();
            let ganancia = 1.0 - profundidad * onda;
            self.volumen = ganancia;
            *l *= ganancia;
            *r *= ganancia;
            self.fase = (self.fase + self.velocidad / self.fs).fract();
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.volumen, self.fase, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const FS: f32 = 48_000.0;

    fn constante(valor: f32, pares: &[(&str, f32)]) -> Vec<f32> {
        let mut pedal = Tremolo::default();
        listo(&mut pedal, FS, pares);
        let mut izq = vec![valor; 48_000];
        let mut der = vec![valor; 48_000];
        procesar(&mut pedal, &mut izq, &mut der, 64);
        assert_eq!(izq, der);
        izq
    }

    fn minimos(senal: &[f32]) -> Vec<usize> {
        (1..senal.len() - 1)
            .filter(|&i| senal[i] < senal[i - 1] && senal[i] <= senal[i + 1])
            .collect()
    }

    #[test]
    fn profundidad_cero_es_identidad() {
        comprobar_identidad(
            &mut Tremolo::default(),
            &[("velocidad_hz", 5.0), ("profundidad", 0.0), ("forma", 0.0)],
        );
    }

    #[test]
    fn cambiar_de_forma_no_truena() {
        let mut pedal = Tremolo::default();
        listo(&mut pedal, FS, &[("velocidad_hz", 5.0), ("profundidad", 1.0), ("forma", 0.0)]);
        for inicio in [2_400, 4_000, 7_000] {
            for forma in [1.0, 0.0] {
                pedal.procesar(&mut vec![1.0; inicio], &mut vec![1.0; inicio]);
                let antes = pedal.volumen;
                pedal.aplicar(&valores(&[("velocidad_hz", 5.0), ("profundidad", 1.0), ("forma", forma)]));
                pedal.procesar(&mut [1.0], &mut [1.0]);
                assert!((pedal.volumen - antes).abs() < 0.02, "{antes} a {}", pedal.volumen);
            }
        }
    }

    #[test]
    fn periodo_correcto() {
        let salida = constante(
            1.0,
            &[("velocidad_hz", 4.0), ("profundidad", 0.8), ("forma", 0.0)],
        );
        let minimos = minimos(&salida);
        assert!(minimos.len() >= 3, "no se encontraron mínimos");
        for par in minimos.windows(2) {
            let distancia = par[1] - par[0];
            assert!(
                distancia.abs_diff(12_000) <= 2,
                "mínimos separados {distancia} muestras"
            );
        }
    }

    #[test]
    fn profundidad_total_llega_a_cero() {
        let salida = constante(
            1.0,
            &[("velocidad_hz", 4.0), ("profundidad", 1.0), ("forma", 0.0)],
        );
        let minimo = salida.iter().cloned().fold(f32::MAX, f32::min);
        assert!(minimo < 0.01, "la ganancia mínima es {minimo}");
    }

    #[test]
    fn cuadrada_sin_clicks() {
        let salida = constante(
            0.5,
            &[("velocidad_hz", 6.0), ("profundidad", 1.0), ("forma", 1.0)],
        );
        assert!(salida_varia(&salida), "la onda cuadrada no modula");
        assert!(
            salto_maximo(&salida) < 0.05,
            "salto de {}",
            salto_maximo(&salida)
        );
    }

    fn salida_varia(senal: &[f32]) -> bool {
        let (min, max) = senal
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        max - min > 0.4
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(
            &mut Tremolo::default(),
            &[("velocidad_hz", 8.0), ("profundidad", 1.0), ("forma", 1.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(
            &mut Tremolo::default(),
            &[("velocidad_hz", 5.0), ("profundidad", 0.7), ("forma", 0.0)],
        );
    }
}
