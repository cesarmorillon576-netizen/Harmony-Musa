use std::collections::HashMap;
use std::sync::Arc;

use nih_plug_egui::egui::{
    self, epaint::Mesh, epaint::Vertex, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, Vec2,
};

pub const MARFIL: Color32 = Color32::from_rgb(0xf3, 0xee, 0xe1);
pub const TINTA: Color32 = Color32::from_rgb(0x24, 0x17, 0x12);
pub const SEPIA: Color32 = Color32::from_rgb(0x5a, 0x46, 0x3a);
pub const LINO: Color32 = Color32::from_rgb(0xd8, 0xcc, 0xb6);
pub const ARENA: Color32 = Color32::from_rgb(0xe8, 0xdf, 0xcc);
pub const ARENA_VIVA: Color32 = Color32::from_rgb(0xdd, 0xd1, 0xba);
pub const GRANATE: Color32 = Color32::from_rgb(0x7c, 0x2b, 0x36);
pub const CREMA: Color32 = Color32::from_rgb(0xf8, 0xec, 0xd8);
pub const BARRO: Color32 = Color32::from_rgb(0xdb, 0xa6, 0x6c);
pub const TIERRA: Color32 = Color32::from_rgb(0x6f, 0x45, 0x26);
pub const LETRA_BARRO: Color32 = Color32::from_rgb(0x45, 0x27, 0x14);
pub const APAGADO: Color32 = Color32::from_rgb(0x8d, 0x7a, 0x69);

pub type Punto = (f32, f32);

pub fn mezclar(a: Color32, b: Color32, v: f32) -> Color32 {
    let v = v.clamp(0.0, 1.0);
    let canal = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * v).round() as u8;
    Color32::from_rgb(canal(a.r(), b.r()), canal(a.g(), b.g()), canal(a.b(), b.b()))
}

pub fn curva(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    (v * v * v * (v * (v * 6.0 - 15.0) + 10.0)).min(1.0)
}

pub fn llegada(v: f32) -> f32 {
    1.0 - (1.0 - v.clamp(0.0, 1.0)).powi(4)
}

#[derive(Default)]
pub struct Suaves {
    valores: HashMap<(&'static str, usize), (f32, f32)>,
    pub dt: f32,
}

impl Suaves {
    pub fn hacia(&mut self, clave: &'static str, i: usize, meta: f32, tau: f32) -> f32 {
        self.desde(clave, i, meta, meta, tau)
    }

    pub fn desde(&mut self, clave: &'static str, i: usize, inicial: f32, meta: f32, tau: f32) -> f32 {
        let (valor, velocidad) = self.valores.entry((clave, i)).or_insert((inicial, 0.0));
        let omega = 1.7 / tau.max(1e-3);
        let x = omega * self.dt;
        let freno = (-x).exp();
        let lejos = *valor - meta;
        let empuje = (*velocidad + omega * lejos) * self.dt;
        *velocidad = (*velocidad - omega * empuje) * freno;
        *valor = meta + (lejos + empuje) * freno;
        if (*valor - meta).abs() < 1e-4 && velocidad.abs() < 1e-3 {
            (*valor, *velocidad) = (meta, 0.0);
        }
        *valor
    }

    pub fn paso(&mut self, clave: &'static str, i: usize, meta: bool, duracion: f32) -> f32 {
        let destino = meta as u8 as f32;
        let (v, _) = self.valores.entry((clave, i)).or_insert((destino, 0.0));
        *v = (*v + (2.0 * destino - 1.0) * self.dt / duracion).clamp(0.0, 1.0);
        *v
    }

    pub fn relevo(&mut self, clave: &'static str, distinto: bool) -> (bool, f32) {
        let (v, _) = self.valores.entry((clave, 0)).or_insert((1.0, 0.0));
        *v += self.dt / 0.068 * if distinto { -1.0 } else { 1.0 };
        let cambia = *v <= 0.0 && distinto;
        *v = v.abs().min(1.0);
        (cambia, curva(*v))
    }

    pub fn presion(&mut self, r: &Response) -> f32 {
        let (v, _) = self.valores.entry(("presion", r.id.value() as usize)).or_default();
        *v = if r.is_pointer_button_down_on() || r.clicked() { 1.0 } else { (*v - self.dt / 0.095).max(0.0) };
        curva(*v)
    }

    pub fn valor(&self, clave: &'static str, i: usize) -> f32 {
        self.valores.get(&(clave, i)).map_or(0.0, |v| v.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Letra {
    Titulo,
    Texto,
    Firme,
}

fn familia_titulo() -> FontFamily {
    FontFamily::Name("titulo".into())
}

pub fn instalar_letras(ctx: &Context) {
    let mut fuentes = FontDefinitions::default();
    fuentes.font_data.insert("marcellus".into(), Arc::new(FontData::from_static(include_bytes!("../../fuentes/Marcellus-Regular.ttf"))));
    let respaldo = fuentes.families[&FontFamily::Proportional].clone();
    let mut titulo = vec!["marcellus".to_string()];
    titulo.extend(respaldo);
    fuentes.families.insert(familia_titulo(), titulo);
    ctx.set_fonts(fuentes);
    ctx.tessellation_options_mut(|o| o.round_text_to_pixels = false);
}

pub struct Lienzo<'a> {
    pub ui: &'a mut Ui,
    pub material: Option<super::texturas::Material>,
    pub z: f32,
    origen: Pos2,
    recorte: Vec<Rect>,
    pintor: Painter,
    pub alfa: f32,
    pub opacidad: f32,
    pub inactivo: bool,
    pub fluido: bool,
}

impl<'a> Lienzo<'a> {
    pub fn nuevo(ui: &'a mut Ui, z: f32) -> Self {
        let pintor = ui.painter().clone();
        let origen = ui.max_rect().min;
        Self { ui, material: None, z, origen, recorte: Vec::new(), pintor, alfa: 1.0, opacidad: 1.0, inactivo: false, fluido: false }
    }

    pub fn punto(&self, (x, y): Punto) -> Pos2 {
        self.origen + Vec2::new(x, y) * self.z
    }

    pub fn marco(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.punto((x, y)), Vec2::new(w, h) * self.z)
    }

    pub fn tinta(&self, color: Color32) -> Color32 {
        let alfa = self.opacidad * self.alfa;
        if alfa >= 1.0 {
            color
        } else {
            color.gamma_multiply(alfa.max(0.0))
        }
    }

    pub fn recortar(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let previo = self.pintor.clip_rect();
        self.recorte.push(previo);
        self.pintor.set_clip_rect(previo.intersect(self.marco(x, y, w, h)));
    }

    pub fn soltar(&mut self) {
        if let Some(previo) = self.recorte.pop() {
            self.pintor.set_clip_rect(previo);
        }
    }

    pub fn caja(&self, x: f32, y: f32, w: f32, h: f32, color: Color32) {
        self.pintor.rect_filled(self.marco(x, y, w, h), CornerRadius::ZERO, self.tinta(color));
    }

    pub fn caja_fluida(&self, x: f32, y: f32, w: f32, h: f32, color: Color32) {
        let caja = egui::epaint::RectShape::filled(self.marco(x, y, w, h), CornerRadius::ZERO, self.tinta(color));
        self.pintor.add(caja.with_round_to_pixels(false));
    }

    pub fn redonda(&self, x: f32, y: f32, w: f32, h: f32, color: Color32, borde: Option<(f32, Color32)>) {
        let radio = CornerRadius::same((h * 0.5 * self.z).min(255.0) as u8);
        let marco = self.marco(x, y, w, h);
        self.pintor.rect_filled(marco, radio, self.tinta(color));
        if let Some((grosor, color)) = borde {
            self.pintor.rect_stroke(marco, radio, Stroke::new(grosor * self.z, self.tinta(color)), StrokeKind::Middle);
        }
    }

    pub fn linea(&self, puntos: &[Punto], grosor: f32, color: Color32) {
        let puntos = puntos.iter().map(|p| self.punto(*p)).collect();
        self.pintor.add(Shape::line(puntos, Stroke::new(grosor * self.z, self.tinta(color))));
    }

    pub fn trazo(&self, puntos: &[Punto], grosor: f32, color: Color32) {
        self.linea(puntos, grosor, color);
        for extremo in [puntos.first(), puntos.last()].into_iter().flatten() {
            self.disco(extremo.0, extremo.1, grosor * 0.5, color);
        }
    }

    pub fn contorno(&self, puntos: &[Punto], grosor: f32, color: Color32) {
        let puntos = puntos.iter().map(|p| self.punto(*p)).collect();
        self.pintor.add(Shape::closed_line(puntos, Stroke::new(grosor * self.z, self.tinta(color))));
    }

    pub fn disco(&self, x: f32, y: f32, r: f32, color: Color32) {
        self.pintor.circle_filled(self.punto((x, y)), r.max(0.0) * self.z, self.tinta(color));
    }

    pub fn aro(&self, x: f32, y: f32, r: f32, grosor: f32, color: Color32) {
        self.pintor.circle_stroke(self.punto((x, y)), r.max(0.0) * self.z, Stroke::new(grosor * self.z, self.tinta(color)));
    }

    pub fn arco(&self, centro: Punto, radios: Punto, desde: f32, hasta: f32, grosor: f32, color: Color32) {
        let pasos = (((hasta - desde).abs() * radios.0.max(radios.1) * self.z / 5.0) as usize).clamp(6, 96);
        let puntos: Vec<Punto> = (0..=pasos)
            .map(|i| {
                let a = desde + (hasta - desde) * i as f32 / pasos as f32;
                (centro.0 + a.cos() * radios.0, centro.1 + a.sin() * radios.1)
            })
            .collect();
        self.linea(&puntos, grosor, color);
    }

    pub fn convexo(&self, puntos: &[Punto], color: Color32) {
        let puntos = puntos.iter().map(|p| self.punto(*p)).collect();
        self.pintor.add(Shape::convex_polygon(puntos, self.tinta(color), Stroke::NONE));
    }

    pub fn abanico(&self, centro: Punto, borde: &[Punto], color: Color32) {
        let color = self.tinta(color);
        let mut malla = Mesh::default();
        malla.colored_vertex(self.punto(centro), color);
        borde.iter().for_each(|p| malla.colored_vertex(self.punto(*p), color));
        for i in 1..borde.len() as u32 {
            malla.add_triangle(0, i, i + 1);
        }
        self.pintor.add(malla);
        self.pintor.add(Shape::closed_line(borde.iter().map(|p| self.punto(*p)).collect(), Stroke::new(0.8f32, color)));
    }

    pub fn moldura(&self, cx: f32, filas: &[(f32, f32)], color: Color32) {
        self.franja(cx, filas.iter().copied(), color);
        let puntos: Vec<Punto> = filas.iter().map(|(y, m)| (cx + m, *y)).chain(filas.iter().rev().map(|(y, m)| (cx - m, *y))).collect();
        self.contorno(&puntos, 1.0, color);
    }

    pub fn franja(&self, cx: f32, filas: impl Iterator<Item = (f32, f32)>, color: Color32) {
        let color = self.tinta(color);
        let mut malla = Mesh::default();
        for (n, (y, medio)) in filas.enumerate() {
            malla.colored_vertex(self.punto((cx - medio, y)), color);
            malla.colored_vertex(self.punto((cx + medio, y)), color);
            if n > 0 {
                let i = n as u32 * 2;
                malla.add_triangle(i - 2, i - 1, i);
                malla.add_triangle(i - 1, i, i + 1);
            }
        }
        self.pintor.add(malla);
    }

    pub fn esmalte(&self, textura: Option<&TextureHandle>, rect: Rect, filas: impl Iterator<Item = (f32, f32, f32)>) {
        let mut malla = Mesh::with_texture(textura.map(TextureHandle::id).unwrap_or_default());
        for (n, (y, a, b)) in filas.enumerate() {
            for x in [a, b] {
                let pos = self.punto((x, y));
                let (uv, color) =
                    if textura.is_some() { (((pos - rect.min) / rect.size()).to_pos2(), Color32::WHITE) } else { (egui::epaint::WHITE_UV, TINTA) };
                malla.vertices.push(Vertex { pos, uv, color: self.tinta(color) });
            }
            if n > 0 {
                let i = n as u32 * 2;
                malla.add_triangle(i - 2, i - 1, i);
                malla.add_triangle(i - 1, i, i + 1);
            }
        }
        self.pintor.add(malla);
    }

    pub fn nube(&self, x: f32, y: f32, r: f32, color: Color32) {
        let centro = self.tinta(color);
        let mut malla = Mesh::default();
        malla.colored_vertex(self.punto((x, y)), centro);
        let lados = 28u32;
        for (k, (radio, fuerza)) in [(0.5, 0.55), (1.0, 0.0)].into_iter().enumerate() {
            for i in 0..lados {
                let (s, c) = (i as f32 / lados as f32 * std::f32::consts::TAU).sin_cos();
                malla.colored_vertex(self.punto((x + c * r * radio, y + s * r * radio)), centro.gamma_multiply(fuerza));
                let (a, b) = (1 + i, 1 + (i + 1) % lados);
                if k == 0 {
                    malla.add_triangle(0, a, b);
                } else {
                    malla.add_triangle(a, b, a + lados);
                    malla.add_triangle(b, a + lados, b + lados);
                }
            }
        }
        self.pintor.add(malla);
    }

    pub fn parrafo(&self, texto: &str, ancho: f32, tamano: f32, color: Color32) -> Arc<egui::Galley> {
        self.pintor.layout(texto.to_string(), self.fuente(tamano, Letra::Texto), self.tinta(color), ancho * self.z)
    }

    pub fn galera(&self, galera: Arc<egui::Galley>, x: f32, y: f32) {
        self.pintor.galley(self.punto((x, y)), galera, Color32::BLACK);
    }

    pub fn retrato(&self, textura: &TextureHandle, x: f32, y: f32, r: f32, giro: f32) {
        let color = self.tinta(Color32::WHITE);
        let mut malla = Mesh::with_texture(textura.id());
        let vertice = |p: Punto, uv: (f32, f32)| Vertex { pos: self.punto(p), uv: Pos2::new(uv.0, uv.1), color };
        malla.vertices.push(vertice((x, y), (0.5, 0.5)));
        let lados = 48u32;
        for i in 0..=lados {
            let a = i as f32 / lados as f32 * std::f32::consts::TAU;
            let (s, c) = a.sin_cos();
            let (sg, cg) = (a + giro).sin_cos();
            malla.vertices.push(vertice((x + cg * r, y + sg * r), (0.5 + c * 0.495, 0.5 + s * 0.495)));
            if i > 0 {
                malla.add_triangle(0, i, i + 1);
            }
        }
        self.pintor.add(malla);
    }

    fn fuente(&self, tamano: f32, letra: Letra) -> FontId {
        let familia = if letra == Letra::Titulo { familia_titulo() } else { FontFamily::Proportional };
        FontId::new((tamano * self.z * 4.0).round() / 4.0, familia)
    }

    pub fn ancho(&self, texto: &str, tamano: f32, letra: Letra) -> f32 {
        self.pintor.layout_no_wrap(texto.to_string(), self.fuente(tamano, letra), Color32::WHITE).size().x / self.z
    }

    #[allow(clippy::too_many_arguments)]
    pub fn texto(&self, texto: &str, x: f32, y: f32, tamano: f32, letra: Letra, color: Color32, alineado: Align2) {
        let color = self.tinta(color);
        let pos = self.punto((x, y));
        let fuente = self.fuente(tamano, letra);
        let galera = self.pintor.layout_no_wrap(texto.to_string(), fuente, color);
        let libre = alineado.anchor_size(pos, galera.size()).min;
        let esquina = if self.fluido { libre } else { libre.round() };
        if letra == Letra::Firme {
            let grosor = (0.6 * self.z).round().max(1.0);
            self.pintor.galley(esquina + Vec2::new(grosor, 0.0), galera.clone(), color);
        }
        self.pintor.galley(esquina, galera, color);
    }

    pub fn ajustado(&self, texto: &str, ancho: f32, tamano: f32, minimo: f32, letra: Letra) -> (String, f32) {
        let real = self.ancho(texto, tamano, letra);
        if real <= ancho {
            return (texto.to_string(), tamano);
        }
        let menor = (tamano * ancho / real).max(minimo);
        if self.ancho(texto, menor, letra) <= ancho + 1.0 {
            return (texto.to_string(), menor);
        }
        let mut corto = texto.to_string();
        while corto.chars().count() > 2 && self.ancho(&format!("{corto}…"), menor, letra) > ancho {
            corto.pop();
        }
        (format!("{}…", corto.trim_end()), menor)
    }

    pub fn foco(&self) {
        let Some(r) = self.ui.memory(|m| m.focused()).and_then(|id| self.ui.ctx().read_response(id)) else { return };
        if r.layer_id != self.ui.layer_id() || !r.rect.is_positive() {
            return;
        }
        let marco = r.rect.shrink(2.0 * self.z);
        for a in [-1.0, 1.0] {
            for b in [-1.0, 1.0] {
                let punta = marco.center() + marco.size() * Vec2::new(a, b) * 0.5;
                let d = (9.0 * self.z).min(marco.height() * 0.38);
                for (grosor, color) in [(4.0, CREMA), (2.0, GRANATE)] {
                    self.pintor
                        .add(Shape::line(vec![punta - Vec2::new(a * d, 0.0), punta, punta - Vec2::new(0.0, b * d)], Stroke::new(grosor * self.z, color)));
                }
            }
        }
    }

    pub fn zona(&mut self, clave: impl std::hash::Hash, x: f32, y: f32, w: f32, h: f32, sentido: Sense) -> Response {
        let marco = if self.inactivo { Rect::NOTHING } else { self.marco(x, y, w, h).intersect(self.pintor.clip_rect()) };
        let id = self.ui.id().with(clave);
        let respuesta = self.ui.interact(marco, id, if self.inactivo { Sense::hover() } else { sentido });
        if respuesta.hovered() && sentido.senses_click() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        respuesta
    }
}

pub fn cubica(a: Punto, b: Punto, c: Punto, d: Punto, pasos: usize) -> Vec<Punto> {
    (0..=pasos)
        .map(|i| {
            let t = i as f32 / pasos as f32;
            let u = 1.0 - t;
            let (p, q, r, s) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (p * a.0 + q * b.0 + r * c.0 + s * d.0, p * a.1 + q * b.1 + r * c.1 + s * d.1)
        })
        .collect()
}
