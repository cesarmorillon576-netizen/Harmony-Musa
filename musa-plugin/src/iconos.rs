use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nih_plug_egui::egui::{ColorImage, Context, TextureHandle, TextureOptions};

pub fn rutas_por_id(dir: &Path) -> HashMap<String, PathBuf> {
    musa_catalogo::listar_presets(dir)
        .into_iter()
        .map(|(ruta, preset)| (preset.id, ruta.join("icono.png")))
        .collect()
}

pub fn cargar(ctx: &Context, id: &str, ruta: &Path) -> Option<TextureHandle> {
    let imagen = image::open(ruta).ok()?.to_rgba8();
    let tamano = [imagen.width() as usize, imagen.height() as usize];
    let color = ColorImage::from_rgba_unmultiplied(tamano, imagen.as_raw());
    Some(ctx.load_texture(format!("icono-{id}"), color, TextureOptions::LINEAR))
}

const NEGRO: [f32; 3] = [21.0, 20.0, 18.0];
const TERRACOTA: [f32; 3] = [184.0, 100.0, 58.0];
const BRONCE: [f32; 3] = [201.0, 162.0, 107.0];
const LADO: u32 = 256;

fn huella(nombre: &str) -> u64 {
    nombre.trim().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn a_segmento(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

fn trazo(p: (f32, f32), puntos: &[(f32, f32)], grueso: f32) -> bool {
    puntos.windows(2).any(|w| a_segmento(p, w[0], w[1]) < grueso)
}

fn espejo(puntos: &[(f32, f32)]) -> Vec<(f32, f32)> {
    puntos.iter().map(|(x, y)| (-x, *y)).collect()
}

fn dentro_elipse(p: (f32, f32), centro: (f32, f32), rx: f32, ry: f32) -> bool {
    ((p.0 - centro.0) / rx).powi(2) + ((p.1 - centro.1) / ry).powi(2) < 1.0
}

fn motivo(p: (f32, f32), cual: u64) -> Option<[f32; 3]> {
    let (x, y) = p;
    let dentro = match cual {
        0 => {
            let brazo = [(-0.12, 0.35), (-0.32, 0.1), (-0.3, -0.25), (-0.18, -0.42)];
            let cuerdas = [-0.09, -0.03, 0.03, 0.09].iter().any(|cx| (x - cx).abs() < 0.012 && (-0.3..0.34).contains(&y));
            trazo(p, &brazo, 0.045)
                || trazo(p, &espejo(&brazo), 0.045)
                || trazo(p, &[(-0.26, -0.3), (0.26, -0.3)], 0.035)
                || dentro_elipse(p, (0.0, 0.38), 0.2, 0.08)
                || cuerdas
        }
        1 => {
            if (0.0..0.04).contains(&y) && dentro_elipse(p, (0.0, 0.08), 0.28, 0.3) {
                return Some(NEGRO);
            }
            let asa = [(-0.1, -0.35), (-0.3, -0.3), (-0.26, -0.05)];
            dentro_elipse(p, (0.0, 0.08), 0.28, 0.3)
                || (x.abs() < 0.1 && (-0.42..-0.15).contains(&y))
                || (x.abs() < 0.17 && (-0.48..-0.42).contains(&y))
                || (x.abs() < 0.12 && (0.36..0.44).contains(&y))
                || trazo(p, &asa, 0.035)
                || trazo(p, &espejo(&asa), 0.035)
        }
        2 => (0..3).any(|k| {
            let base = -0.3 + 0.3 * k as f32;
            x.abs() < 0.6 && (y - (base + 0.08 * (x * 9.0 + k as f32).sin())).abs() < 0.035
        }),
        _ => {
            let r = (x * x + y * y).sqrt();
            if r < 0.06 {
                return Some(NEGRO);
            }
            let angulo = y.atan2(x).rem_euclid(std::f32::consts::TAU / 12.0) - std::f32::consts::TAU / 24.0;
            r < 0.2 || ((0.27..0.55).contains(&r) && (angulo * r).abs() < 0.035)
        }
    };
    dentro.then_some(TERRACOTA)
}

fn greca(r: f32, angulo: f32) -> bool {
    let s = (angulo / std::f32::consts::TAU * 24.0).rem_euclid(1.0);
    let t = (r - 0.74) / 0.12;
    t < 0.18
        || s < 0.18
        || (t > 0.82 && s < 0.75)
        || ((0.57..0.75).contains(&s) && t > 0.4)
        || ((0.4..0.58).contains(&t) && (0.35..0.75).contains(&s))
}

fn color_en(u: f32, v: f32, huella: u64) -> [f32; 3] {
    let r = (u * u + v * v).sqrt();
    if (0.9..0.95).contains(&r) {
        return BRONCE;
    }
    if (0.74..0.86).contains(&r) {
        return if greca(r, v.atan2(u)) { TERRACOTA } else { NEGRO };
    }
    if r >= 0.74 {
        return NEGRO;
    }
    let giro = (((huella >> 8) % 31) as f32 - 15.0).to_radians();
    let escala = 0.9 + ((huella >> 16) % 16) as f32 / 100.0;
    let (seno, coseno) = giro.sin_cos();
    let p = ((u * coseno + v * seno) / escala, (-u * seno + v * coseno) / escala);
    motivo(p, huella % 4).unwrap_or(NEGRO)
}

pub fn dibujar(nombre: &str) -> image::RgbImage {
    let h = huella(nombre);
    let mitad = LADO as f32 / 2.0;
    image::RgbImage::from_fn(LADO, LADO, |x, y| {
        let mut suma = [0.0f32; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let c = color_en((x as f32 + dx - mitad) / mitad, (y as f32 + dy - mitad) / mitad, h);
            for k in 0..3 {
                suma[k] += c[k] / 4.0;
            }
        }
        image::Rgb(suma.map(|c| c.round() as u8))
    })
}

pub fn guardar(carpeta: &Path, nombre: &str) -> Result<(), String> {
    dibujar(nombre).save(carpeta.join("icono.png")).map_err(|e| format!("No se pudo guardar el icono: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_icono_es_estable_y_cambia_con_el_nombre() {
        let a = dibujar("Mi sonido");
        assert_eq!(a.dimensions(), (256, 256));
        assert_eq!(a, dibujar("Mi sonido"));
        assert_ne!(a, dibujar("Fuego negro"));
    }
}
