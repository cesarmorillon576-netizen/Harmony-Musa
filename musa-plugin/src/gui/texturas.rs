use super::escena::radio_vasija;
use super::lienzo::*;
use super::*;
use egui::{ColorImage, Pos2, Rect, TextureOptions};

const SEMILLA: u32 = 0x8ad7c931;
const TOPE: usize = 12_000_000 / 4;

#[derive(Clone, Copy, PartialEq)]
pub struct Medidas {
    pub banda: Punto,
    pub cuerpo: Punto,
    pub dientes: f32,
    pub escala: f32,
}

impl Medidas {
    fn mapas(self) -> [[usize; 2]; 5] {
        let mut z = self.escala;
        loop {
            let medida = |(x, y): Punto| [x, y].map(|v| (v * z).round().max(1.0) as usize);
            let cuerpo = medida(self.cuerpo);
            let mapas = [[509, 421], medida(self.banda), cuerpo, cuerpo, medida((60.0, 60.0))];
            if mapas.iter().map(|[w, h]| w * h).sum::<usize>() <= TOPE && mapas.iter().all(|[w, h]| *w <= 4096 && *h <= 2048) {
                return mapas;
            }
            z *= 0.95;
        }
    }
}

#[derive(Clone)]
pub struct Material {
    pub papel: TextureHandle,
    pub teatro: [TextureHandle; 2],
    pub barro: TextureHandle,
    pub barniz: TextureHandle,
    pub torno: TextureHandle,
}

#[derive(Default)]
pub struct Horno {
    #[cfg(test)]
    pub plano: bool,
    pedido: Option<Medidas>,
    horno: Option<Mutex<mpsc::Receiver<[ColorImage; 6]>>>,
    pub listo: Option<Material>,
}

impl Horno {
    #[cfg(test)]
    pub fn trabajando(&self) -> bool {
        self.horno.is_some()
    }

    pub fn pedir(&mut self, ctx: &Context, medidas: Medidas) -> Option<Material> {
        #[cfg(test)]
        if self.plano {
            return None;
        }
        if let Some(horno) = &mut self.horno {
            match horno.get_mut().unwrap().try_recv() {
                Ok(mapas) if self.pedido == Some(medidas) => {
                    let [papel, izq, der, barro, barniz, torno] = mapas.map(|mapa| ctx.load_texture("Musa", mapa, TextureOptions::LINEAR));
                    self.listo = Some(Material { papel, teatro: [izq, der], barro, barniz, torno });
                }
                Err(mpsc::TryRecvError::Empty) => return self.listo.clone(),
                _ => (),
            }
            self.horno = None;
        }
        if self.pedido != Some(medidas) || self.listo.is_none() {
            self.pedido = Some(medidas);
            let (envio, recibido) = mpsc::channel();
            self.horno = Some(Mutex::new(recibido));
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                if envio.send(hornear(medidas)).is_ok() {
                    ctx.request_repaint();
                }
            });
        }
        self.listo.clone()
    }
}

fn azar(x: i32, y: i32) -> f32 {
    let mut n = SEMILLA ^ (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as i32 as f32 / 2147483648.0
}

fn veta(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (a, b) = (curva(x - i as f32), curva(y - j as f32));
    let fila = |j| azar(i, j) * (1.0 - a) + azar(i + 1, j) * a;
    fila(j) * (1.0 - b) + fila(j + 1) * b
}

pub fn cerdas(i: usize, u: f32) -> f32 {
    let y = u * 46.0;
    let x = i as f32 * 19.0;
    let punta = veta(x, y) * 4.5 + veta(x + 3.0, y * 0.32) * 7.0 - 54.0 * u.abs().powi(3);
    punta * curva((u.abs() - 0.17) * 9.0)
}

fn tono(c: Color32, v: f32) -> Color32 {
    let d = v.round() as i16;
    let canal = |x| (x as i16 + d).clamp(0, 255) as u8;
    Color32::from_rgb(canal(c.r()), canal(c.g()), canal(c.b()))
}

fn mapa([w, h]: [usize; 2], pintar: impl Fn(f32, f32, f32) -> Color32) -> ColorImage {
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            pixels.push(pintar((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32, azar(x as i32, y as i32)));
        }
    }
    ColorImage { size: [w, h], pixels }
}

fn hornear(m: Medidas) -> [ColorImage; 6] {
    let [papel, banda, cuerpo, _, torno] = m.mapas();
    let z = cuerpo[1] as f32 / m.cuerpo.1;
    let papel = mapa(papel, |u, v, g| {
        let (x, y) = (u * 509.0 / z.sqrt(), v * 421.0 / z.sqrt());
        let hebras = veta(x * 0.08, y * 0.92 + 0.3 * veta(x / 9.0, y / 9.0)) + veta((x + y) * 0.48, (x - y) * 0.09);
        tono(MARFIL, g * 1.9 + hebras * 1.35 + veta(x * 0.18, y * 0.18) * 1.5)
    });
    let mitad = banda[0] / 2;
    let teatro = |desde: usize, largo: usize| {
        mapa([largo, banda[1]], |u, v, g| {
            let u = (u * largo as f32 + desde as f32) / banda[0] as f32;
            let (w, h) = m.banda;
            let x = 226.8 + ((u - 1.0) * w + 14.0) * 120.0 / h;
            let y = v * 120.0;
            estampa(x, y, 600.0 / h, g, h * banda[0] as f32 / (120.0 * w), w * 120.0 / h)
        })
    };
    let pieza = |negro| {
        mapa(cuerpo, |u, v, g| {
            let (x, y) = ((u - 0.5) * m.cuerpo.0, v * m.cuerpo.1);
            let s = (2.0 * u - 1.0) / radio_vasija(v);
            let curva = y + s * s * (1.8 + 2.6 * v) + 0.45 * veta(x / 72.0, y / 23.0);
            let torno = veta(x / 24.0, curva * 0.83) + 0.65 * veta(x / 114.0, curva * 0.35);
            let coccion = 4.0 * veta(x / 62.0, y / 37.0) + 7.0 * (0.32 - s * s);
            let mineral = if g < -0.994 {
                -14.0
            } else if g > 0.996 {
                11.0
            } else {
                0.0
            };
            let paso = (m.cuerpo.1 - m.dientes) / PEDALES as f32;
            let raya = (y / paso).round() * paso;
            let borde = (y - raya + 0.42 * veta(x / 32.0, raya) + 0.17 * veta(x / 4.5, raya)).abs();
            if negro {
                let huella = veta(x / 68.0, curva * 0.86 + 70.0);
                let base = tono(TINTA, g * 2.3 + torno * 2.3 + coccion * 0.6 + huella * 3.1 + mineral * 0.4);
                mezclar(base, BARRO, (0.49 - borde) * z + 0.5)
            } else {
                let base = tono(BARRO, (g * 4.2 + veta(x / 2.4, y / 2.4) * 3.0 + torno * 1.1 + coccion * 1.25 + mineral).max(-23.0));
                mezclar(base, TIERRA, ((0.36 - borde) * z + 0.5).clamp(0.0, 1.0) * 0.83)
            }
        })
    };
    let torno = mapa(torno, |u, v, g| {
        let r = (u - 0.5).hypot(v - 0.5) * 60.0;
        let delta = (r * 1.68 + veta(u * 4.0, v * 4.0) * 0.3).cos() * 3.6 + g * 2.6 + veta(u * 7.0, v * 7.0) * 4.5;
        if delta > 0.0 {
            CREMA.gamma_multiply(delta / 190.0)
        } else {
            Color32::BLACK.gamma_multiply(-delta / 38.0)
        }
    });
    [papel, teatro(0, mitad), teatro(mitad, banda[0] - mitad), pieza(false), pieza(true), torno]
}

pub fn papel(l: &Lienzo, rect: Rect) {
    let Some(t) = &l.material else { return };
    let pp = l.ui.ctx().pixels_per_point();
    let [w, h] = t.papel.size().map(|v| v as f32 / pp);
    let p = l.ui.painter().with_clip_rect(rect);
    for j in 0..(rect.height() / h).ceil() as i32 {
        for i in 0..(rect.width() / w).ceil() as i32 {
            let min = rect.min + Vec2::new(i as f32 * w, j as f32 * h);
            let (a, b) = ((i % 2) as f32, (j % 2) as f32);
            let uv = Rect { min: Pos2::new(a, b), max: Pos2::new(1.0 - a, 1.0 - b) };
            p.image(t.papel.id(), Rect::from_min_size(min, Vec2::new(w, h)), uv, l.tinta(Color32::WHITE));
        }
    }
}

fn amplitud(ancho: f32) -> f32 {
    ((ancho - 760.0) / 510.0).clamp(0.43, 1.0)
}

pub fn banda(l: &Lienzo, rect: Rect, titulo: f32) {
    let Some(m) = &l.material else { return };
    let [a, b] = m.teatro.each_ref().map(|t| t.size()[0] as f32);
    let medio = rect.left() + rect.width() * a / (a + b);
    let uv = Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0));
    for (t, desde, hasta) in [(&m.teatro[0], rect.left(), medio), (&m.teatro[1], medio, rect.right())] {
        l.ui.painter().image(t.id(), Rect::from_x_y_ranges(desde..=hasta, rect.y_range()), uv, Color32::WHITE);
    }
    let escala = rect.height() / 120.0;
    let paisaje = rect.right() - 14.0 * l.z - (453.6 + 345.0 * amplitud(rect.width() / escala)) * escala;
    let fin = l.punto((titulo + 10.0, 0.0)).x;
    if fin > paisaje {
        let mut tinta = egui::Mesh::with_texture(m.teatro[0].id());
        let inicio = rect.left().max(paisaje - 44.0 * escala);
        for (i, (x, alfa)) in [(inicio, 0), (paisaje, 255), (fin, 255), (fin + 48.0 * escala, 0)].into_iter().enumerate() {
            for v in [0.0, 1.0] {
                let pos = Pos2::new(x, rect.top() + v * rect.height());
                let uv = Pos2::new((x - inicio) / rect.width() * 0.62, v);
                tinta.vertices.push(egui::epaint::Vertex { pos, uv, color: Color32::from_white_alpha(alfa) });
            }
            if i > 0 {
                let j = i as u32 * 2;
                tinta.add_triangle(j - 2, j - 1, j);
                tinta.add_triangle(j - 1, j, j + 1);
            }
        }
        l.ui.painter().add(tinta);
    }
}

fn estampa(x: f32, y: f32, centro: f32, g: f32, z: f32, ancho: f32) -> Color32 {
    let rgb = Color32::from_rgb;
    let tinta = rgb(65, 30, 46);
    let ciruela = rgb(90, 38, 57);
    let coral = rgb(212, 119, 101);
    let luz = rgb(255, 208, 147);
    let cubrir = |d: f32| (d * z + 0.5).clamp(0.0, 1.0);
    let dy = (y - centro).max(0.0);
    let r = (x / 1.8).hypot(dy / 0.86) / 126.0;
    let grano = g * 3.3 + veta(x * 0.5, y * 0.5) * 2.0;
    if r < 1.007 {
        let angulo = (x / 1.8).atan2(dy / 0.86);
        let fila = (r - 0.4) * 7.0 / 0.6;
        let distancia = 108.36 / (1.0 - 0.77 * angulo.sin().powi(2)).sqrt();
        let escalon = (fila.rem_euclid(1.0) - 0.5) * distancia * 0.6 / 7.0;
        let junta = (angulo * 8.0 / std::f32::consts::PI + 0.5).rem_euclid(1.0) - 0.5;
        let veta = grano + veta(x / 8.0, dy / 2.8) * 3.6;
        let mut piedra = mezclar(rgb(85, 31, 46), rgb(130, 54, 61), cubrir(escalon - 1.6));
        piedra = mezclar(piedra, rgb(193, 102, 87), cubrir(0.56 - (escalon - 1.6).abs()));
        let bloque = (junta * 6.0 + 0.25 * (fila.floor() % 2.0)).rem_euclid(1.0);
        piedra = tono(piedra, -18.0 * cubrir(0.47 - bloque.min(1.0 - bloque) * r * 12.0));
        let paso = junta.abs() * r * 65.0;
        let grada = if !(-1.0..=3.8).contains(&escalon) { rgb(137, 63, 67) } else { ciruela };
        piedra = mezclar(piedra, grada, cubrir(2.8 - paso));
        piedra = mezclar(piedra, tinta, cubrir(0.7 - (paso - 2.8).abs()));
        if r < 0.4 {
            piedra = mezclar(rgb(96, 33, 48), rgb(139, 59, 62), cubrir((r - 0.29) * distancia));
            piedra = mezclar(piedra, coral, cubrir(0.5 - (r - 0.31).abs() * distancia));
        }
        piedra = mezclar(piedra, tinta, cubrir(1.5 - (r - 1.0).abs() * distancia));
        piedra = mezclar(piedra, coral, cubrir(0.6 - ((r - 1.0) * distancia + 1.4).abs()));
        piedra = mezclar(piedra, ciruela, cubrir(centro - y - 0.8));
        return tono(mezclar(piedra, coral, cubrir(0.6 - (y - centro).abs())), veta);
    }

    let amplitud = amplitud(ancho);
    let u = (x + 226.8) / amplitud;
    let fibra = y + veta(x / 120.0, y / 26.0) * 2.7 + (x / 81.0 + y / 23.0).sin() * 1.2;
    let madera = veta(x / 64.0, fibra * 0.66) * 3.3 + (fibra * 1.7 + veta(x / 63.0, y / 6.0) * 2.5).sin() * 1.4;
    let fondo = tono(GRANATE, grano * 0.78 + madera + veta(x / 110.0, y / 43.0) * 4.0);
    if u < -420.0 {
        return fondo;
    }
    let sol = -108.0 * amplitud;
    let cielo = curva((fibra + 12.0) / 88.0);
    let mut color = mezclar(rgb(122, 42, 65), rgb(236, 137, 105), cielo);
    color = tono(color, madera * 1.4);
    color = mezclar(color, luz, cubrir((10.0 + 4.4 * amplitud) - (x + 226.8 - sol).hypot(y - 37.5)));
    let sierra = |x: f32| veta(x / 32.0, 1.7) * 6.0 + veta(x / 9.0, 0.3) * 2.0 + veta(x / 2.4, 7.0) * 0.64;
    for (d, altura, pico, base, tinta) in
        [(-32.0, 35.0, 115.0, 69.0, rgb(177, 82, 87)), (-305.0, 32.0, 191.0, 69.0, rgb(142, 61, 77)), (23.0, 31.0, 154.0, 79.0, rgb(103, 44, 65))]
    {
        let cima = base - altura * (1.0 - ((u - d) / pico).abs()).max(0.0) + sierra(u + d);
        color = mezclar(color, tono(tinta, veta(x / 26.0, y / 3.0) * 3.0), cubrir(y - cima));
    }
    if y > 66.0 {
        let ola = veta(x * 0.056, y * 0.72);
        let agua = tono(rgb(160, 66, 78), veta(x / 24.0, y * 0.75) * 10.0 + ola * 6.0);
        let reflejo = (x + 226.8 - sol + ola * 15.0).abs();
        let trazo = if reflejo < 12.0 + (y - 66.0) * 0.19 && ola > -0.16 { rgb(246, 169, 115) } else { coral };
        let mar = mezclar(agua, trazo, curva(ola * 1.64 + 0.19 - reflejo * 0.007));
        color = mezclar(color, mar, cubrir(y - 66.5));
        color = mezclar(color, rgb(237, 148, 111), cubrir(0.65 - (y - 66.6).abs()));
        let cabo = (u - 18.0) * 0.15 + sierra(u) * 0.45 + 16.0;
        color = mezclar(color, ciruela, cubrir(cabo - (y - 69.0).abs()));
    }
    let loma = 60.0 + (u + 260.0) * 0.28 + sierra(u + 10.0) * 0.68;
    color = mezclar(color, ciruela, cubrir(y - loma));
    let roca = 76.0 + (u + 239.0) * 0.28 + sierra(u - 40.0) * 0.63;
    color = mezclar(color, tinta, cubrir(y - roca));
    let orilla = 111.0 - (u + 87.0) * 0.19 + sierra(u - 70.0) * 0.53;
    color = mezclar(color, ciruela, cubrir(y - orilla));
    let zocalo = 118.0 - (u + 114.0) * 0.14 + sierra(u) * 0.4;
    color = mezclar(color, tinta, cubrir(y - zocalo));
    for (lugar, pie, h, w) in [(-291.0, 77.0, 52.0, 5.0), (-273.0, 84.0, 74.0, 7.0), (-252.0, 86.0, 46.0, 4.6), (-185.0, 98.0, 37.0, 4.3)] {
        let v = (pie - y) / h;
        if (0.0..1.0).contains(&v) {
            let dx = (u - lugar + 0.7 * (v * 6.0).sin()).abs() * amplitud;
            let rama = (v * std::f32::consts::PI).sin().max(0.0).powf(0.65) * w * (1.35 - v) + veta(x * 0.57, y * 0.74) * 1.25;
            color = mezclar(color, tinta, cubrir(rama.max(0.8 * (1.0 - v)) - dx));
        }
    }
    mezclar(fondo, tono(color, grano), curva((u + 410.0) / 186.0))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn contraste(a: Color32, b: Color32) -> f32 {
        let luminancia = |c: Color32| {
            let [r, g, b, _] = c.to_array().map(|v| {
                let t = v as f32 / 255.0;
                if t <= 0.04045 {
                    t / 12.92
                } else {
                    ((t + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (luminancia(a), luminancia(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn semilla_promedios_y_contraste() {
        let m = Medidas { banda: (1048.0, 120.0), cuerpo: (398.0, 464.0), dientes: 17.0, escala: 1.0 };
        let mapas = hornear(m);
        assert!(mapas == hornear(m));
        for (i, base, texto) in [(0, MARFIL, SEPIA), (1, GRANATE, CREMA), (3, BARRO, LETRA_BARRO), (4, TINTA, CREMA)] {
            let mapa = &mapas[i];
            let [w, h] = mapa.size;
            let mut peor = f32::MAX;
            let mut media = [0.0; 3];
            let mut n = 0.0;
            for (k, &color) in mapa.pixels.iter().enumerate() {
                let x = k % w;
                let y = k / w;
                if i == 1 && x > w / 5 {
                    continue;
                }
                if i == 3 || i == 4 {
                    let v = (y as f32 + 0.5) / h as f32;
                    if (2.0 * (x as f32 + 0.5) / w as f32 - 1.0).abs() > radio_vasija(v) {
                        continue;
                    }
                    if (((y as f32 + 0.5) * PEDALES as f32 / (h as f32 - m.dientes)).fract() - 0.5).abs() > 0.37 {
                        continue;
                    }
                }
                peor = peor.min(contraste(color, texto));
                for (c, v) in media.iter_mut().zip(color.to_array()) {
                    *c += v as f64;
                }
                n += 1.0;
            }
            let media = media.map(|s| s / n);
            println!("Mapa {i}: {media:?}, mínimo {peor:.2}");
            assert!(peor >= 4.5);
            assert!(media.iter().zip(base.to_array()).all(|(v, b)| (v - b as f64).abs() < 2.5));
        }
    }
}
