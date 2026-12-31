use std::collections::BTreeMap;
use std::f32::consts::TAU;

use super::biquad::{Biquad, Forma};
use super::{valor, Pedal};

const FRECUENCIA_GRAVES: f32 = 200.0;
const FRECUENCIA_MEDIOS: f32 = 800.0;
const Q_MEDIOS: f32 = 0.7;
const FRECUENCIA_AGUDOS: f32 = 4_000.0;
const BLOQUE_CONTROL: usize = 32;

#[derive(Default)]
pub struct Eq {
    fs: f32,
    filtros: [[Biquad; 3]; 2],
    graves: f32,
    medios: f32,
    agudos: f32,
    actuales: [f32; 3],
    cruces: [f32; 2],
    bandas: [f32; 3],
    gemelos: bool,
}

impl Eq {
    fn configurar(&mut self, ganancias: [f32; 3]) {
        self.actuales = ganancias;
        for canal in &mut self.filtros {
            canal[0].configurar(Forma::EstanteBajo, FRECUENCIA_GRAVES, self.fs, ganancias[0]);
            canal[1].configurar(
                Forma::Campana(Q_MEDIOS),
                FRECUENCIA_MEDIOS,
                self.fs,
                ganancias[1],
            );
            canal[2].configurar(Forma::EstanteAlto, FRECUENCIA_AGUDOS, self.fs, ganancias[2]);
        }
    }

    fn medir_desde_cero(&mut self) {
        self.bandas = [0.0; 3];
    }

    fn medir(&mut self, muestras: &[f32]) {
        for x in muestras {
            self.cruces[0] += (x - self.cruces[0]) * (TAU * 220.0 / self.fs);
            self.cruces[1] += (x - self.cruces[1]) * (TAU * 1_800.0 / self.fs);
            let partes = [self.cruces[0], self.cruces[1] - self.cruces[0], x - self.cruces[1]];
            for (banda, parte) in self.bandas.iter_mut().zip(partes) {
                *banda = banda.max(parte.abs());
            }
        }
    }

    fn objetivos(&self) -> [f32; 3] {
        [self.graves, self.medios, self.agudos]
    }
}

impl Pedal for Eq {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.configurar(self.objetivos());
    }

    fn reiniciar(&mut self) {
        self.configurar(self.objetivos());
        self.filtros
            .iter_mut()
            .flatten()
            .for_each(Biquad::reiniciar);
        self.gemelos = true;
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.graves = valor(valores, "graves_db", 0.0).clamp(-12.0, 12.0);
        self.medios = valor(valores, "medios_db", 0.0).clamp(-12.0, 12.0);
        self.agudos = valor(valores, "agudos_db", 0.0).clamp(-12.0, 12.0);
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        self.medir_desde_cero();
        let iguales = izq == der;
        if self.gemelos && !iguales {
            self.filtros[1] = self.filtros[0];
        }
        self.gemelos &= iguales;
        for (bloque_izq, bloque_der) in izq
            .chunks_mut(BLOQUE_CONTROL)
            .zip(der.chunks_mut(BLOQUE_CONTROL))
        {
            let objetivos = self.objetivos();
            if objetivos != self.actuales {
                let paso = 0.5 * bloque_izq.len() as f32 / BLOQUE_CONTROL as f32;
                let siguiente = std::array::from_fn(|i| {
                    self.actuales[i] + (objetivos[i] - self.actuales[i]).clamp(-paso, paso)
                });
                self.configurar(siguiente);
            }
            for (canal, muestras) in [&mut *bloque_izq, &mut *bloque_der].into_iter().take(if self.gemelos { 1 } else { 2 }).enumerate() {
                for x in muestras.iter_mut() {
                    *x = self.filtros[canal]
                        .iter_mut()
                        .fold(*x, |s, f| f.procesar(s));
                }
            }
            if self.gemelos {
                bloque_der.copy_from_slice(bloque_izq);
            }
            self.medir(bloque_izq);
        }
    }

    fn pulso(&self) -> [f32; 3] {
        self.bandas
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    #[test]
    fn plano_es_identidad() {
        comprobar_identidad(
            &mut Eq::default(),
            &[("graves_db", 0.0), ("medios_db", 0.0), ("agudos_db", 0.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(
            &mut Eq::default(),
            &[("graves_db", 9.0), ("medios_db", -6.0), ("agudos_db", 9.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(
            &mut Eq::default(),
            &[("graves_db", 6.0), ("medios_db", 3.0), ("agudos_db", -3.0)],
        );
    }

    #[test]
    fn eq_realza_graves() {
        let fs = 48_000.0;
        let mut pedal = Eq::default();
        listo(
            &mut pedal,
            fs,
            &[("graves_db", 12.0), ("medios_db", 0.0), ("agudos_db", 0.0)],
        );
        let original = seno(80.0, 0.1, 48_000, fs);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 512);
        let ganancia_db = 20.0 * (pico(&izq[24_000..]) / pico(&original[24_000..])).log10();
        assert!(ganancia_db >= 9.0, "solo {ganancia_db} dB");
    }

    #[test]
    fn el_cambio_dura_lo_mismo_con_cualquier_bloque() {
        let fs = 48_000.0;
        let original = seno(60.0, 0.1, 4_800, fs);
        let medir = |bloque: usize| {
            let mut pedal = Eq::default();
            listo(&mut pedal, fs, &[("graves_db", 0.0)]);
            pedal.aplicar(&[("graves_db".to_string(), 12.0)].into_iter().collect());
            let (mut izq, mut der) = (original.clone(), original.clone());
            procesar(&mut pedal, &mut izq, &mut der, bloque);
            rms_db(&izq[..960])
        };
        let diferencia = medir(1) - medir(64);
        assert!(diferencia.abs() < 0.3, "{diferencia:.2} dB");
    }
}
