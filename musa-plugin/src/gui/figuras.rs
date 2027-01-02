use std::f32::consts::{PI, TAU};

use musa_catalogo::PedalId;
use nih_plug_egui::egui::Color32;

use super::lienzo::{cubica, curva, Lienzo, Punto};

#[derive(Clone, Copy, Default)]
pub struct Gesto {
    pub viva: bool,
    pub tiempo: f32,
    pub pulso: [f32; 3],
    pub ecos: [f32; 4],
}

#[allow(clippy::too_many_arguments)]
fn onda(l: &Lienzo, centro: Punto, ancho: f32, alto: f32, vueltas: f32, fase: f32, grosor: f32, color: Color32) {
    let puntos: Vec<Punto> = (0..=26)
        .map(|i| {
            let u = i as f32 / 26.0;
            (centro.0 - ancho / 2.0 + ancho * u, centro.1 + alto * (u * vueltas * TAU + fase).sin())
        })
        .collect();
    l.linea(&puntos, grosor, color);
}

pub fn dibujar(l: &Lienzo, id: PedalId, x: f32, y: f32, r: f32, color: Color32, g: &Gesto) {
    let g = if g.viva { *g } else { Gesto::default() };
    let [a, b, c] = g.pulso;
    match id {
        PedalId::Puerta => {
            let abierta = r * 0.72 * a;
            let techo = [(x - r, y + r * 0.8), (x - r, y - r * 0.5), (x, y - r), (x + r, y - r * 0.5), (x + r, y + r * 0.8)];
            l.linea(&techo, 1.8, color);
            let hoja = (r * 0.78 - abierta).max(r * 0.1);
            l.caja_fluida(x - r * 0.8, y - r * 0.38, hoja, r * 1.18, color);
            l.caja_fluida(x + r * 0.8 - hoja, y - r * 0.38, hoja, r * 1.18, color);
        }
        PedalId::Octavador => {
            let fuerza = if g.viva { 0.4 + 0.6 * a } else { 0.9 };
            onda(l, (x, y - r * 0.45), r * 2.0, r * 0.36 * fuerza, 3.0, -b, 1.8, color);
            onda(l, (x, y + r * 0.45), r * 2.0, r * 0.46 * fuerza, 1.5, -b * 0.5, 3.0, color);
        }
        PedalId::Overdrive => {
            for (lado, medio, alto, crece) in [(-1.0, 0.32, 0.4, 0.55), (1.0, 0.32, 0.35, 0.6), (0.0, 0.42, 0.6, 0.62)] {
                let base = x + lado * r * 0.42;
                let vaiven = (g.tiempo * 7.0 + lado * 2.0).sin() * r * 0.16 * a;
                let punta = (base + lado * r * 0.1 + vaiven, y - r * (alto + crece * a));
                let (izq, der) = ((base - r * medio, y + r * 0.8), (base + r * medio, y + r * 0.8));
                let mut borde = cubica(izq, (izq.0 - r * 0.2, y + r * 0.1), (base - r * 0.1 + vaiven * 0.5, y - r * 0.15), punta, 9);
                borde.extend(cubica(punta, (base + r * 0.16, y - r * 0.15), (der.0 + r * 0.2, y + r * 0.1), der, 9));
                l.abanico((base, y + r * 0.8), &borde, color);
            }
        }
        PedalId::Compresor => {
            let medio = r * (0.9 - 0.5 * a);
            l.caja_fluida(x - r, y - medio - 2.5, r * 2.0, 4.5, color);
            l.caja_fluida(x - r, y + medio - 2.0, r * 2.0, 4.5, color);
            onda(l, (x, y), r * 1.7, medio * 0.6, 3.0, g.tiempo * 3.0, 1.7, color);
        }
        PedalId::Eq => {
            let alturas = if g.viva { [a, b, c].map(|v| 0.3 + 0.7 * v) } else { [0.75, 0.45, 0.95] };
            for (i, alto) in alturas.into_iter().enumerate() {
                let cx = x + (i as f32 - 1.0) * r * 0.7;
                let alto = r * 1.6 * alto;
                let pie = y + r * 0.8;
                l.caja_fluida(cx - r * 0.28, pie - alto - 3.0, r * 0.56, 3.0, color);
                l.caja_fluida(cx - r * 0.28, pie, r * 0.56, 3.0, color);
                for d in [-0.17, 0.0, 0.17] {
                    l.caja_fluida(cx + d * r - 1.1, pie - alto, 2.2, alto, color);
                }
            }
        }
        PedalId::Chorus => {
            let separa = 0.35 + 0.9 * b * (a * TAU).sin();
            for i in [-1.0, 0.0, 1.0] {
                onda(l, (x, y + i * r * 0.46), r * 2.0, r * 0.24, 1.5, i * (0.9 + separa), 1.9, color);
            }
        }
        PedalId::Flanger => {
            let corrido = 0.45 + 0.55 * b * (a * TAU).sin();
            for (n, grosor, suave) in [(2.0, 1.1, 0.45), (1.0, 1.7, 0.7), (0.0, 2.8, 1.0)] {
                onda(l, (x, y), r * 2.0, r * 0.7, 1.5, n * corrido * 1.3, grosor, color.gamma_multiply(suave));
            }
        }
        PedalId::Phaser => {
            for i in 0..4 {
                let sentido = if i % 2 == 0 { 1.0 } else { -1.0 };
                let desde = sentido * b * (a * TAU).sin() * (0.8 + 0.35 * i as f32) + i as f32;
                l.arco((x, y), (r * (0.25 + i as f32 * 0.25), r * (0.25 + i as f32 * 0.25)), desde, desde + 5.0, 2.1, color);
            }
        }
        PedalId::Tremolo => {
            let volumen = 0.6 + a;
            let puntos: Vec<Punto> = (0..=44)
                .map(|i| {
                    let u = i as f32 / 44.0;
                    (x - r + 2.0 * r * u, y + r * 0.85 * volumen * (u * 31.0).sin() * (u * PI).sin())
                })
                .collect();
            l.linea(&puntos, 1.8, color);
        }
        PedalId::Doblador => {
            for (lado, tono) in [(1.0, 0.6), (-1.0, 1.0)] {
                let suelta = if lado > 0.0 { b * r * 0.3 } else { 0.0 };
                pua(l, x + lado * r * (0.5 + 0.22 * a), y + suelta, r * 0.62, color.gamma_multiply(tono));
            }
        }
        PedalId::Delay => {
            for (i, eco) in g.ecos.into_iter().enumerate().rev() {
                let i = i as f32;
                let tono = color.gamma_multiply((1.0 - i * 0.2 + eco * 0.3).min(1.0));
                l.disco(x - r * 0.8 + i * r * 0.56, y, r * (0.32 - i * 0.055) * (1.0 + 0.55 * eco), tono);
            }
        }
        PedalId::Reverb => {
            let foco = (x, y + r * 0.7);
            l.disco(foco.0, foco.1, r * 0.2, color);
            for i in 0..4 {
                let (radio, suave) = if g.viva {
                    let q = (g.tiempo + i as f32 / 4.0).fract();
                    (q, curva(q * 8.0) * (1.0 - curva(q)) * (0.3 + 0.7 * a))
                } else {
                    ((i + 1) as f32 / 4.0, 1.0)
                };
                let radio = r * 1.5 * radio;
                l.arco(foco, (radio, radio), PI * 1.13, PI * 1.87, 2.0, color.gamma_multiply(suave));
            }
        }
    }
}

pub fn lira(l: &Lienzo, x: f32, y: f32, alto: f32, color: Color32, temblor: f32, tiempo: f32) {
    let h = alto;
    for s in [-1.0, 1.0] {
        let brazo = cubica((x + s * h * 0.14, y + h * 0.32), (x + s * h * 0.42, y + h * 0.2), (x + s * h * 0.42, y - h * 0.05), (x + s * h * 0.22, y - h * 0.42), 12);
        l.linea(&brazo, h * 0.06, color);
    }
    l.linea(&[(x - h * 0.28, y - h * 0.28), (x + h * 0.28, y - h * 0.28)], h * 0.075, color);
    for i in -2..=2 {
        let i = i as f32;
        let vibra = (tiempo * 45.0 + i).sin() * temblor * h * 0.05;
        l.linea(&[(x + i * h * 0.055, y - h * 0.28), (x + i * h * 0.05 + vibra, y), (x + i * h * 0.05, y + h * 0.32)], h * 0.028, color);
    }
    l.linea(&[(x - h * 0.15, y + h * 0.32), (x, y + h * 0.46), (x + h * 0.15, y + h * 0.32)], h * 0.075, color);
}

pub fn pua(l: &Lienzo, x: f32, y: f32, r: f32, color: Color32) {
    let punta = (x, y + r * 1.15);
    let mut borde = cubica(punta, (x - r * 0.5, y + r * 0.75), (x - r * 1.25, y - r * 0.35), (x - r * 0.85, y - r * 0.8), 8);
    borde.extend(cubica((x - r * 0.85, y - r * 0.8), (x - r * 0.5, y - r * 1.1), (x + r * 0.5, y - r * 1.1), (x + r * 0.85, y - r * 0.8), 8));
    borde.extend(cubica((x + r * 0.85, y - r * 0.8), (x + r * 1.25, y - r * 0.35), (x + r * 0.5, y + r * 0.75), punta, 8));
    l.convexo(&borde, color);
}
