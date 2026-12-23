use std::collections::BTreeMap;

use super::biquad::{Biquad, Forma};
use super::{valor, Pedal, Rampa};

const ETAPAS: usize = 6;

const FILTROS: [(Etapa, f32, f32); ETAPAS] = [
    (Etapa::PasaAltos(0.7), 75.0, 0.0),
    (Etapa::Campana(1.4), 110.0, 3.5),
    (Etapa::Campana(0.9), 400.0, -2.5),
    (Etapa::Campana(1.2), 2_500.0, 3.0),
    (Etapa::PasaBajos(0.9), 5_000.0, 0.0),
    (Etapa::PasaBajos(0.6), 6_500.0, 0.0),
];

const FILTROS_BAJO: [(Etapa, f32, f32); ETAPAS] = [
    (Etapa::PasaAltos(0.7), 35.0, 0.0),
    (Etapa::Campana(1.0), 80.0, 3.0),
    (Etapa::Campana(0.9), 500.0, -2.0),
    (Etapa::Campana(1.2), 1_800.0, 1.5),
    (Etapa::PasaBajos(0.8), 4_000.0, 0.0),
    (Etapa::PasaBajos(0.6), 5_500.0, 0.0),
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
    filtros: [[[Biquad; ETAPAS]; 2]; 2],
    bajo: Rampa,
}

impl Default for Gabinete {
    fn default() -> Self {
        let mut gabinete = Self {
            filtros: [[[Biquad::default(); ETAPAS]; 2]; 2],
            bajo: Rampa::nueva(30.0),
        };
        gabinete.configurar(48_000.0);
        gabinete
    }
}

impl Gabinete {
    fn configurar(&mut self, fs: f32) {
        for (banco, tabla) in self.filtros.iter_mut().zip([FILTROS, FILTROS_BAJO]) {
            for canal in banco {
                for (filtro, (etapa, hz, db)) in canal.iter_mut().zip(tabla) {
                    filtro.configurar(etapa.forma(), hz.min(fs * 0.45), fs, db);
                }
            }
        }
    }
}

fn pasar(filtros: &mut [Biquad; ETAPAS], x: f32) -> f32 {
    filtros.iter_mut().fold(x, |x, f| f.procesar(x))
}

impl Pedal for Gabinete {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.configurar(frecuencia);
        self.bajo.preparar(frecuencia);
    }

    fn reiniciar(&mut self) {
        self.filtros
            .iter_mut()
            .flatten()
            .flatten()
            .for_each(Biquad::reiniciar);
        self.bajo.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.bajo
            .objetivo(if valor(valores, "tipo", 0.0) >= 0.5 { 1.0 } else { 0.0 });
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let [guitarra, bajo] = &mut self.filtros;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let m = self.bajo.siguiente();
            for (canal, muestra) in [l, r].into_iter().enumerate() {
                let x = *muestra;
                *muestra = if m == 0.0 && self.bajo.estable() {
                    pasar(&mut guitarra[canal], x)
                } else if m == 1.0 && self.bajo.estable() {
                    pasar(&mut bajo[canal], x)
                } else {
                    let g = pasar(&mut guitarra[canal], x);
                    g + (pasar(&mut bajo[canal], x) - g) * m
                };
            }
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

    fn nivel(pares: &[(&str, f32)], frecuencia: f32) -> f32 {
        let mut pedal = Gabinete::default();
        listo(&mut pedal, FS, pares);
        let original = seno(frecuencia, 0.3, 48_000, FS);
        let (mut izq, mut der) = (original.clone(), original);
        procesar(&mut pedal, &mut izq, &mut der, 64);
        rms_db(&izq[24_000..])
    }

    #[test]
    fn la_bocina_de_bajo_deja_pasar_los_graves() {
        let guitarra = nivel(&[("tipo", 0.0)], 45.0);
        let bajo = nivel(&[("tipo", 1.0)], 45.0);
        let entrada = rms_db(&seno(45.0, 0.3, 24_000, FS));
        assert!(bajo > entrada - 2.0 && bajo > guitarra + 6.0, "entrada {entrada} bajo {bajo} guitarra {guitarra}");
        assert!(nivel(&[("tipo", 1.0)], 8_000.0) < nivel(&[("tipo", 1.0)], 1_000.0) - 12.0);
    }

    #[test]
    fn cambiar_de_bocina_no_da_golpe() {
        let mut pedal = Gabinete::default();
        listo(&mut pedal, FS, &[("tipo", 0.0)]);
        let original = seno(110.0, 0.5, 96_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
            if n == 400 {
                pedal.aplicar(&valores(&[("tipo", 1.0)]));
            }
            pedal.procesar(i, d);
        }
        assert!(salto_maximo(&izq[24_000..]) < 0.05, "salto de {}", salto_maximo(&izq[24_000..]));
    }
}

