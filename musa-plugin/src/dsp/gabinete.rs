use std::collections::BTreeMap;

use super::biquad::{Biquad, Forma};
use super::Pedal;

const ETAPAS: usize = 6;

const FILTROS: [(Etapa, f32, f32); ETAPAS] = [
    (Etapa::PasaAltos(0.7), 75.0, 0.0),
    (Etapa::Campana(1.4), 110.0, 3.5),
    (Etapa::Campana(0.9), 400.0, -2.5),
    (Etapa::Campana(1.2), 2_500.0, 3.0),
    (Etapa::PasaBajos(0.9), 5_000.0, 0.0),
    (Etapa::PasaBajos(0.6), 6_500.0, 0.0),
];

#[derive(Clone, Copy)]
enum Etapa {
    PasaAltos(f32),
    Campana(f32),
    PasaBajos(f32),
}

impl Etapa {
    fn forma(self) -> Forma {
        match self {
            Etapa::PasaAltos(q) => Forma::PasaAltos(q),
            Etapa::Campana(q) => Forma::Campana(q),
            Etapa::PasaBajos(q) => Forma::PasaBajos(q),
        }
    }
}

pub struct Gabinete {
    filtros: [[Biquad; ETAPAS]; 2],
}

impl Default for Gabinete {
    fn default() -> Self {
        let mut gabinete = Self {
            filtros: [[Biquad::default(); ETAPAS]; 2],
        };
        gabinete.configurar(48_000.0);
        gabinete
    }
}

impl Gabinete {
    fn configurar(&mut self, fs: f32) {
        for canal in &mut self.filtros {
            for (filtro, (etapa, hz, db)) in canal.iter_mut().zip(FILTROS) {
                filtro.configurar(etapa.forma(), hz.min(fs * 0.45), fs, db);
            }
        }
    }
}

impl Pedal for Gabinete {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.configurar(frecuencia);
    }

    fn reiniciar(&mut self) {
        self.filtros
            .iter_mut()
            .flatten()
            .for_each(Biquad::reiniciar);
    }

    fn aplicar(&mut self, _valores: &BTreeMap<String, f32>) {}

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let [filtros_izq, filtros_der] = &mut self.filtros;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            *l = filtros_izq.iter_mut().fold(*l, |x, f| f.procesar(x));
            *r = filtros_der.iter_mut().fold(*r, |x, f| f.procesar(x));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const FS: f32 = 48_000.0;

    fn ganancia_db(frecuencia: f32) -> f32 {
        let mut gabinete = Gabinete::default();
        listo(&mut gabinete, FS, &[]);
        let entrada = seno(frecuencia, 0.5, 48_000, FS);
        let (mut izq, mut der) = (entrada.clone(), entrada.clone());
        procesar(&mut gabinete, &mut izq, &mut der, 256);
        rms_db(&izq[24_000..]) - rms_db(&entrada[24_000..])
    }

    #[test]
    fn deja_pasar_el_cuerpo_de_la_guitarra() {
        for hz in [200.0, 1_000.0] {
            let g = ganancia_db(hz);
            assert!(g.abs() < 3.0, "{hz} Hz: {g:.1} dB");
        }
        assert!(ganancia_db(2_500.0) > 0.0);
    }

    #[test]
    fn corta_el_zumbido_agudo_de_la_senal_directa() {
        assert!(ganancia_db(8_000.0) < -12.0);
        assert!(ganancia_db(12_000.0) < -24.0);
    }

    #[test]
    fn quita_retumbe_bajo() {
        assert!(ganancia_db(30.0) < -6.0);
    }

    #[test]
    fn estable_y_sin_asignaciones() {
        comprobar_estable(&mut Gabinete::default(), &[]);
        comprobar_sin_asignaciones(&mut Gabinete::default(), &[]);
    }
}
