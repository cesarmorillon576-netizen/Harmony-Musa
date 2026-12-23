use std::f32::consts::PI;

use super::chorus::leer_interpolado;

const GRANO_MS: f32 = 20.0;
const BUSQUEDA_MS: f32 = 12.0;
const VENTANA: usize = 64;

#[derive(Default, Clone, Copy)]
pub struct Cabeza {
    fase: f32,
    desplazamientos: [f32; 2],
}

impl Cabeza {
    pub fn reiniciar(&mut self) {
        *self = Self::default();
    }
}

pub struct Granos {
    linea: Vec<f32>,
    escritura: usize,
    grano: f32,
    candidatas: Vec<f32>,
}

impl Default for Granos {
    fn default() -> Self {
        Self {
            linea: Vec::new(),
            escritura: 0,
            grano: 1.0,
            candidatas: Vec::new(),
        }
    }
}

fn producto(a: &[f32], b: &[f32]) -> f32 {
    let mut suma = [0.0f32; 8];
    for (x, y) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for i in 0..8 {
            suma[i] += x[i] * y[i];
        }
    }
    suma.iter().sum()
}

impl Granos {
    pub fn preparar(&mut self, frecuencia: f32) {
        self.grano = GRANO_MS / 1000.0 * frecuencia;
        self.candidatas = vec![0.0; (BUSQUEDA_MS / 1000.0 * frecuencia) as usize + VENTANA - 1];
        self.linea = vec![0.0; self.grano as usize + self.candidatas.len() + 5];
        self.escritura = 0;
    }

    pub fn reiniciar(&mut self) {
        self.linea.fill(0.0);
    }

    pub fn escribir(&mut self, x: f32) {
        self.linea[self.escritura] = x;
    }

    pub fn avanzar(&mut self) {
        self.escritura = (self.escritura + 1) % self.linea.len();
    }

    fn muestra(&self, retardo: usize) -> f32 {
        let largo = self.linea.len();
        self.linea[(self.escritura + largo - retardo % largo) % largo]
    }

    fn mejor_desplazamiento(&mut self, base: f32, otro: f32) -> f32 {
        let (base, otro) = (base as usize, otro as usize);
        let referencia: [f32; VENTANA] = std::array::from_fn(|i| self.muestra(otro + i));
        for i in 0..self.candidatas.len() {
            self.candidatas[i] = self.muestra(base + i);
        }
        let mut mejor = (f32::MIN, 0);
        for (s, ventana) in self.candidatas.windows(VENTANA).enumerate().step_by(2) {
            let puntaje = producto(ventana, &referencia) / (producto(ventana, ventana) + 1e-9).sqrt();
            if puntaje > mejor.0 {
                mejor = (puntaje, s);
            }
        }
        mejor.1 as f32
    }

    pub fn leer(&mut self, cabeza: &mut Cabeza, razon: f32) -> f32 {
        let anterior = cabeza.fase;
        let fase = (anterior + (1.0 - razon) / self.grano).rem_euclid(1.0);
        cabeza.fase = fase;
        for k in 0..2 {
            let antes = (anterior + 0.5 * k as f32) % 1.0;
            let ahora = (fase + 0.5 * k as f32) % 1.0;
            if (ahora - antes).abs() > 0.5 {
                let otro = ((fase + 0.5 * (1 - k) as f32) % 1.0) * self.grano + cabeza.desplazamientos[1 - k];
                cabeza.desplazamientos[k] = self.mejor_desplazamiento(ahora * self.grano, otro);
            }
        }
        let mut suma = 0.0;
        for k in 0..2 {
            let fase_k = (fase + 0.5 * k as f32) % 1.0;
            let ventana = (PI * fase_k).sin().powi(2);
            let retardo = fase_k * self.grano + cabeza.desplazamientos[k];
            suma += ventana * leer_interpolado(&self.linea, self.escritura, retardo);
        }
        suma
    }
}
