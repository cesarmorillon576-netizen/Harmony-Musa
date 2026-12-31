use std::collections::BTreeMap;

use musa_catalogo::Gabinete as Modelo;

use super::biquad::{Biquad, Forma};
use super::{db_a_ganancia, valor, Pedal, Rampa};

const ETAPAS: usize = 10;

type Curva = (f32, &'static [(Etapa, f32, f32)]);

const CLASICO: Curva = (
    0.0,
    &[
        (Etapa::PasaAltos(0.7), 75.0, 0.0),
        (Etapa::Campana(1.4), 110.0, 3.5),
        (Etapa::Campana(0.9), 400.0, -2.5),
        (Etapa::Campana(1.2), 2_500.0, 3.0),
        (Etapa::PasaBajos(0.9), 5_000.0, 0.0),
        (Etapa::PasaBajos(0.6), 6_500.0, 0.0),
    ],
);

const ABIERTO: Curva = (
    0.3,
    &[
        (Etapa::PasaAltos(0.7), 95.0, 0.0),
        (Etapa::Campana(1.5), 135.0, 1.5),
        (Etapa::Campana(1.0), 380.0, -2.5),
        (Etapa::Campana(1.2), 1_300.0, -1.5),
        (Etapa::Campana(1.3), 2_900.0, 4.0),
        (Etapa::Campana(2.5), 4_300.0, 2.5),
        (Etapa::PasaBajos(0.55), 6_800.0, 0.0),
        (Etapa::PasaBajos(1.1), 7_200.0, 0.0),
    ],
);

const BRILLANTE: Curva = (
    0.4,
    &[
        (Etapa::PasaAltos(0.8), 80.0, 0.0),
        (Etapa::Campana(1.4), 125.0, 2.5),
        (Etapa::Campana(0.8), 480.0, -3.0),
        (Etapa::Campana(1.5), 2_100.0, 2.5),
        (Etapa::Campana(1.6), 3_700.0, 5.0),
        (Etapa::Campana(3.0), 5_200.0, -2.0),
        (Etapa::PasaBajos(0.55), 7_500.0, 0.0),
        (Etapa::PasaBajos(1.2), 8_000.0, 0.0),
    ],
);

const ROCKERO: Curva = (
    -2.5,
    &[
        (Etapa::PasaAltos(0.9), 78.0, 0.0),
        (Etapa::Campana(1.4), 118.0, 3.5),
        (Etapa::Campana(1.2), 330.0, -2.0),
        (Etapa::Campana(0.8), 750.0, 2.5),
        (Etapa::Campana(1.5), 2_500.0, 5.5),
        (Etapa::Campana(3.0), 4_000.0, -2.5),
        (Etapa::PasaBajos(0.55), 5_800.0, 0.0),
        (Etapa::PasaBajos(0.75), 6_100.0, 0.0),
        (Etapa::PasaBajos(1.3), 6_500.0, 0.0),
    ],
);

const MODERNO: Curva = (
    1.1,
    &[
        (Etapa::PasaAltos(1.0), 82.0, 0.0),
        (Etapa::Campana(1.8), 112.0, 4.0),
        (Etapa::Campana(0.9), 420.0, -4.5),
        (Etapa::Campana(1.6), 1_500.0, 1.5),
        (Etapa::Campana(1.6), 2_900.0, 5.0),
        (Etapa::Campana(4.0), 4_400.0, -4.0),
        (Etapa::PasaBajos(0.55), 6_000.0, 0.0),
        (Etapa::PasaBajos(0.75), 6_300.0, 0.0),
        (Etapa::PasaBajos(1.3), 6_600.0, 0.0),
    ],
);

const BAJO_CLASICO: Curva = (
    0.0,
    &[
        (Etapa::PasaAltos(0.7), 35.0, 0.0),
        (Etapa::Campana(1.0), 80.0, 3.0),
        (Etapa::Campana(0.9), 500.0, -2.0),
        (Etapa::Campana(1.2), 1_800.0, 1.5),
        (Etapa::PasaBajos(0.8), 4_000.0, 0.0),
        (Etapa::PasaBajos(0.6), 5_500.0, 0.0),
    ],
);

const BAJO_PEGADA: Curva = (
    -0.2,
    &[
        (Etapa::PasaAltos(0.8), 48.0, 0.0),
        (Etapa::Campana(1.2), 100.0, 3.0),
        (Etapa::Campana(0.9), 420.0, -3.5),
        (Etapa::Campana(1.0), 1_100.0, 1.5),
        (Etapa::Campana(1.4), 2_800.0, 4.0),
        (Etapa::PasaBajos(0.55), 6_000.0, 0.0),
        (Etapa::PasaBajos(1.1), 6_500.0, 0.0),
    ],
);

const BAJO_REDONDO: Curva = (
    -0.6,
    &[
        (Etapa::PasaAltos(0.8), 32.0, 0.0),
        (Etapa::Campana(1.0), 62.0, 3.5),
        (Etapa::Campana(0.8), 240.0, 1.5),
        (Etapa::Campana(0.9), 900.0, -3.0),
        (Etapa::PasaBajos(0.55), 2_800.0, 0.0),
        (Etapa::PasaBajos(1.1), 3_200.0, 0.0),
    ],
);

fn curva_de(modelo: Modelo) -> Curva {
    match modelo {
        Modelo::Guitarra | Modelo::Apagado => CLASICO,
        Modelo::Abierto => ABIERTO,
        Modelo::Brillante => BRILLANTE,
        Modelo::Rockero => ROCKERO,
        Modelo::Moderno => MODERNO,
        Modelo::Bajo => BAJO_CLASICO,
        Modelo::BajoPegada => BAJO_PEGADA,
        Modelo::BajoRedondo => BAJO_REDONDO,
    }
}

pub const MODELOS: [Modelo; 8] = [
    Modelo::Guitarra,
    Modelo::Abierto,
    Modelo::Brillante,
    Modelo::Rockero,
    Modelo::Moderno,
    Modelo::Bajo,
    Modelo::BajoPegada,
    Modelo::BajoRedondo,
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

#[derive(Clone, Copy)]
struct Bocina {
    modelo: Modelo,
    filtros: [[Biquad; ETAPAS]; 2],
    usados: usize,
    ganancia: f32,
}

impl Bocina {
    fn nueva(modelo: Modelo, fs: f32) -> Self {
        let (db, etapas) = curva_de(modelo);
        let mut filtros = [[Biquad::default(); ETAPAS]; 2];
        for canal in &mut filtros {
            for (filtro, (etapa, hz, db)) in canal.iter_mut().zip(etapas) {
                filtro.configurar(etapa.forma(), hz.min(fs * 0.45), fs, *db);
            }
        }
        Self { modelo, filtros, usados: etapas.len(), ganancia: db_a_ganancia(db) }
    }

    fn pasar(&mut self, canal: usize, x: f32) -> f32 {
        self.filtros[canal][..self.usados].iter_mut().fold(x * self.ganancia, |x, f| f.procesar(x))
    }
}

pub struct Gabinete {
    fs: f32,
    actual: Bocina,
    previa: Bocina,
    pedido: Modelo,
    fundido: Rampa,
    gemelos: bool,
}

impl Default for Gabinete {
    fn default() -> Self {
        let bocina = Bocina::nueva(Modelo::Guitarra, 48_000.0);
        let mut fundido = Rampa::nueva(30.0);
        fundido.fijar(1.0);
        Self { fs: 48_000.0, actual: bocina, previa: bocina, pedido: Modelo::Guitarra, fundido, gemelos: true }
    }
}

impl Gabinete {
    fn cambiar(&mut self) {
        if self.pedido != self.actual.modelo && self.fundido.estable() {
            self.previa = self.actual;
            self.actual = Bocina::nueva(self.pedido, self.fs);
            self.fundido.fijar(0.0);
            self.fundido.objetivo(1.0);
        }
    }
}

impl Pedal for Gabinete {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.fundido.preparar(frecuencia);
        self.reiniciar();
    }

    fn reiniciar(&mut self) {
        self.actual = Bocina::nueva(self.pedido, self.fs);
        self.fundido.fijar(1.0);
        self.gemelos = true;
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        let cual = valor(valores, "tipo", 0.0).round().max(0.0) as usize;
        self.pedido = MODELOS[cual.min(MODELOS.len() - 1)];
        self.cambiar();
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        self.cambiar();
        let iguales = izq == der;
        if self.gemelos && !iguales {
            self.actual.filtros[1] = self.actual.filtros[0];
            self.previa.filtros[1] = self.previa.filtros[0];
        }
        self.gemelos &= iguales;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let m = self.fundido.siguiente();
            for (canal, muestra) in [&mut *l, &mut *r].into_iter().take(if self.gemelos { 1 } else { 2 }).enumerate() {
                let x = *muestra;
                *muestra = self.actual.pasar(canal, x);
                if m < 1.0 {
                    let vieja = self.previa.pasar(canal, x);
                    *muestra = vieja + (*muestra - vieja) * m;
                }
            }
            if self.gemelos {
                *r = *l;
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
        let bajo = nivel(&[("tipo", 5.0)], 45.0);
        let entrada = rms_db(&seno(45.0, 0.3, 24_000, FS));
        assert!(bajo > entrada - 2.0 && bajo > guitarra + 6.0, "entrada {entrada} bajo {bajo} guitarra {guitarra}");
        assert!(nivel(&[("tipo", 5.0)], 8_000.0) < nivel(&[("tipo", 5.0)], 1_000.0) - 12.0);
    }

    #[test]
    fn cambiar_de_bocina_no_da_golpe() {
        let mut pedal = Gabinete::default();
        listo(&mut pedal, FS, &[("tipo", 0.0)]);
        let original = seno(110.0, 0.5, 96_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
            if n == 400 {
                pedal.aplicar(&valores(&[("tipo", 3.0)]));
            }
            pedal.procesar(i, d);
        }
        assert!(salto_maximo(&izq[24_000..]) < 0.05, "salto de {}", salto_maximo(&izq[24_000..]));
    }

    #[test]
    fn cada_gabinete_suena_distinto_y_al_mismo_volumen() {
        let curva = |tipo: usize, hz: f32| nivel(&[("tipo", tipo as f32)], hz) - rms_db(&seno(hz, 0.3, 24_000, FS));
        let tonos = [60.0, 120.0, 400.0, 750.0, 1_500.0, 2_500.0, 4_000.0, 6_000.0];
        for (a, uno) in MODELOS.iter().enumerate() {
            for (b, otro) in MODELOS.iter().enumerate().skip(a + 1) {
                let lejos = tonos.iter().map(|hz| (curva(a, *hz) - curva(b, *hz)).abs()).fold(0.0, f32::max);
                assert!(lejos > 3.0, "{uno:?} y {otro:?}: {lejos:.1} dB");
            }
        }
        let acorde: Vec<f32> = [110.0, 164.8, 220.0, 330.0].iter().map(|hz| cuerda(*hz, 0.5, 0.0, 48_000, FS)).fold(vec![0.0; 48_000], |mut s, c| {
            s.iter_mut().zip(c).for_each(|(a, b)| *a += 0.1 * b);
            s
        });
        let suena = |tipo: usize| {
            let mut pedal = Gabinete::default();
            listo(&mut pedal, FS, &[("tipo", tipo as f32)]);
            let (mut i, mut d) = (acorde.clone(), acorde.clone());
            procesar(&mut pedal, &mut i, &mut d, 256);
            rms_db(&i)
        };
        for (tipo, modelo) in MODELOS.iter().enumerate().take(5).skip(1) {
            assert!((suena(tipo) - suena(0)).abs() < 3.0, "{modelo:?}");
        }
    }

    #[test]
    fn pasar_por_todos_los_gabinetes_no_truena() {
        let mut pedal = Gabinete::default();
        listo(&mut pedal, FS, &[("tipo", 0.0)]);
        let mut izq = seno(110.0, 0.5, 96_000, FS);
        let mut der = izq.clone();
        for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
            if n > 200 {
                pedal.aplicar(&valores(&[("tipo", (n / 9 % 8) as f32)]));
            }
            pedal.procesar(i, d);
        }
        assert!(salto_maximo(&izq[9_600..]) < 0.05, "{}", salto_maximo(&izq[9_600..]));
    }
}
