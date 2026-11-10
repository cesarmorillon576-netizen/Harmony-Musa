use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use musa_catalogo::{ParamSpec, PedalConfig, PedalId, Preset, ORDEN_CADENA, PEDALES};
use nih_plug::prelude::*;
use nih_plug_egui::create_egui_editor;
use nih_plug_egui::egui::{
    self, epaint::Mesh, Align2, Color32, Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

use crate::ajustes;
use crate::iconos;
use crate::params::{Modo, MusaParams};
use crate::presets::{calibrar, dir_presets};
use crate::{recargar_presets, Estado};

pub const ANCHO: u32 = 840;
pub const ALTO: u32 = 660;

const FONDO_ARRIBA: Color32 = Color32::from_rgb(0x26, 0x26, 0x23);
const FONDO_MEDIO: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1c);
const FONDO_ABAJO: Color32 = Color32::from_rgb(0x17, 0x17, 0x15);
const PERGAMINO: Color32 = Color32::from_rgb(0xd8, 0xcb, 0xb3);
const BRONCE: Color32 = Color32::from_rgb(0xc9, 0xa2, 0x6b);
const BRONCE_CLARO: Color32 = Color32::from_rgb(0xe3, 0xc2, 0x8f);
const TEXTO_TENUE: Color32 = Color32::from_rgb(0x9a, 0x91, 0x7f);
const APAGADO: Color32 = Color32::from_rgb(0x3a, 0x38, 0x33);

const NOMBRES_PEDALES: [&str; PEDALES] = [
    "Puerta",
    "Overdrive",
    "Compresor",
    "EQ",
    "Chorus",
    "Phaser",
    "Trémolo",
    "Delay",
    "Reverb",
];

#[derive(Default)]
struct EstadoGui {
    rutas: HashMap<String, PathBuf>,
    iconos: HashMap<String, Option<TextureHandle>>,
    editando: Option<PedalId>,
    recalibrar: Option<(usize, Instant)>,
    sin_guardar: bool,
    aviso: Option<(String, Instant)>,
}

impl EstadoGui {
    fn recargar(&mut self, params: &MusaParams, estado: &Estado) {
        recargar_presets(params);
        estado.recargas.fetch_add(1, Ordering::Release);
        self.rutas = iconos::rutas_por_id(&dir_presets());
        self.iconos.clear();
        self.sin_guardar = false;
        self.recalibrar = None;
    }

    fn avisar(&mut self, texto: impl Into<String>) {
        self.aviso = Some((texto.into(), Instant::now()));
    }

    fn carpeta(&self, preset: &Preset) -> PathBuf {
        if let Some(carpeta) = self
            .rutas
            .get(&preset.id)
            .and_then(|ruta| ruta.parent().map(Path::to_path_buf))
        {
            return carpeta;
        }
        let base = musa_catalogo::slug(&preset.nombre);
        let carpeta = dir_presets().join(&base);
        let ajena = musa_catalogo::leer_preset(&carpeta.join("preset.json"))
            .is_ok_and(|otro| otro.id != preset.id);
        if ajena {
            let sufijo: String = preset.id.chars().take(8).collect();
            dir_presets().join(format!("{base}-{sufijo}"))
        } else {
            carpeta
        }
    }

    fn icono(&mut self, ctx: &Context, id: &str) -> Option<TextureHandle> {
        if !self.iconos.contains_key(id) {
            let textura = self
                .rutas
                .get(id)
                .and_then(|ruta| iconos::cargar(ctx, id, ruta));
            self.iconos.insert(id.to_string(), textura);
        }
        self.iconos.get(id).cloned().flatten()
    }
}

fn con_alfa(color: Color32, alfa: u8) -> Color32 {
    color.gamma_multiply(alfa as f32 / 255.0)
}

fn espaciado(texto: &str) -> String {
    texto
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join("\u{2009}\u{2009}")
}

fn pintar_fondo(ui: &Ui) {
    let rect = ui.ctx().screen_rect();
    let medio = rect.top() + rect.height() * 0.55;
    let mut malla = Mesh::default();
    for (y, color) in [
        (rect.top(), FONDO_ARRIBA),
        (medio, FONDO_MEDIO),
        (rect.bottom(), FONDO_ABAJO),
    ] {
        malla.colored_vertex(Pos2::new(rect.left(), y), color);
        malla.colored_vertex(Pos2::new(rect.right(), y), color);
    }
    for fila in 0..2u32 {
        let i = fila * 2;
        malla.add_triangle(i, i + 1, i + 3);
        malla.add_triangle(i, i + 3, i + 2);
    }
    ui.painter().add(malla);
}

fn disco_radial(ui: &Ui, centro: Pos2, radio: f32, dentro: Color32, fuera: Color32) {
    let mut malla = Mesh::default();
    malla.colored_vertex(centro, dentro);
    let lados = 64;
    for i in 0..=lados {
        let angulo = i as f32 / lados as f32 * std::f32::consts::TAU;
        malla.colored_vertex(centro + Vec2::angled(angulo) * radio, fuera);
    }
    for i in 1..=lados as u32 {
        malla.add_triangle(0, i, i + 1);
    }
    ui.painter().add(malla);
}

fn greca(ui: &Ui, izquierda: f32, derecha: f32, y: f32) {
    let alto = 10.0;
    let paso = 20.0;
    let trazo = Stroke::new(1.4, con_alfa(PERGAMINO, 140));
    let pintor = ui.painter();
    pintor.line_segment(
        [Pos2::new(izquierda, y - 3.0), Pos2::new(derecha, y - 3.0)],
        Stroke::new(1.0, con_alfa(PERGAMINO, 80)),
    );
    pintor.line_segment(
        [
            Pos2::new(izquierda, y + alto + 3.0),
            Pos2::new(derecha, y + alto + 3.0),
        ],
        Stroke::new(1.0, con_alfa(PERGAMINO, 80)),
    );
    let mut x = izquierda;
    while x + paso <= derecha {
        let puntos = [
            Pos2::new(x, y + alto),
            Pos2::new(x, y),
            Pos2::new(x + paso * 0.7, y),
            Pos2::new(x + paso * 0.7, y + alto * 0.65),
            Pos2::new(x + paso * 0.35, y + alto * 0.65),
            Pos2::new(x + paso * 0.35, y + alto * 0.3),
        ];
        pintor.add(egui::Shape::line(puntos.to_vec(), trazo));
        pintor.line_segment(
            [Pos2::new(x, y + alto), Pos2::new(x + paso, y + alto)],
            trazo,
        );
        x += paso;
    }
}

fn lira(ui: &Ui, centro: Pos2, alto: f32, color: Color32) {
    use egui::epaint::QuadraticBezierShape;
    let a = alto / 2.0;
    let grosor = (alto / 22.0).max(1.0);
    let trazo = Stroke::new(grosor, color);
    let pintor = ui.painter();
    for lado in [-1.0f32, 1.0] {
        let brazo = [
            centro + Vec2::new(lado * a * 0.28, a * 0.62),
            centro + Vec2::new(lado * a * 0.95, a * 0.35),
            centro + Vec2::new(lado * a * 0.42, -a * 0.72),
        ];
        pintor.add(QuadraticBezierShape::from_points_stroke(
            brazo,
            false,
            Color32::TRANSPARENT,
            trazo,
        ));
        let rizo = [
            centro + Vec2::new(lado * a * 0.42, -a * 0.72),
            centro + Vec2::new(lado * a * 0.30, -a * 1.0),
            centro + Vec2::new(lado * a * 0.62, -a * 0.95),
        ];
        pintor.add(QuadraticBezierShape::from_points_stroke(
            rizo,
            false,
            Color32::TRANSPARENT,
            trazo,
        ));
    }
    let base = [
        centro + Vec2::new(-a * 0.28, a * 0.62),
        centro + Vec2::new(0.0, a * 0.95),
        centro + Vec2::new(a * 0.28, a * 0.62),
    ];
    pintor.add(QuadraticBezierShape::from_points_stroke(
        base,
        false,
        Color32::TRANSPARENT,
        trazo,
    ));
    let barra_y = -a * 0.58;
    pintor.line_segment(
        [
            centro + Vec2::new(-a * 0.52, barra_y),
            centro + Vec2::new(a * 0.52, barra_y),
        ],
        Stroke::new(grosor * 1.3, color),
    );
    let cuerdas = 5;
    for i in 0..cuerdas {
        let x = (i as f32 / (cuerdas - 1) as f32 - 0.5) * a * 0.44;
        pintor.line_segment(
            [
                centro + Vec2::new(x, barra_y),
                centro + Vec2::new(x * 0.8, a * 0.66),
            ],
            Stroke::new(grosor * 0.55, color.gamma_multiply(0.8)),
        );
    }
}

fn boton(ui: &mut Ui, texto: &str) -> bool {
    let galeria =
        ui.painter()
            .layout_no_wrap(texto.to_string(), FontId::proportional(13.0), PERGAMINO);
    let tamano = galeria.size() + Vec2::new(26.0, 12.0);
    let (rect, respuesta) = ui.allocate_exact_size(tamano, Sense::click());
    let fondo = if respuesta.hovered() {
        con_alfa(PERGAMINO, 60)
    } else {
        con_alfa(PERGAMINO, 25)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(14), fondo);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0, con_alfa(PERGAMINO, 160)),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galeria.size() / 2.0, galeria, PERGAMINO);
    respuesta.clicked()
}

fn boton_alterno(ui: &mut Ui, texto: &str, activo: bool) -> bool {
    let galeria =
        ui.painter()
            .layout_no_wrap(texto.to_string(), FontId::proportional(13.0), PERGAMINO);
    let tamano = galeria.size() + Vec2::new(26.0, 12.0);
    let (rect, respuesta) = ui.allocate_exact_size(tamano, Sense::click());
    let fondo = match (activo, respuesta.hovered()) {
        (true, true) => con_alfa(BRONCE, 120),
        (true, false) => con_alfa(BRONCE, 85),
        (false, true) => con_alfa(PERGAMINO, 60),
        (false, false) => con_alfa(PERGAMINO, 25),
    };
    let borde = if activo {
        BRONCE
    } else {
        con_alfa(PERGAMINO, 160)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(14), fondo);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0, borde),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galeria.size() / 2.0, galeria, PERGAMINO);
    respuesta
        .on_hover_text("Simula la bocina de un amplificador; apágalo si ya usas uno")
        .clicked()
}

fn imagen_circular(ui: &Ui, textura: &TextureHandle, centro: Pos2, radio: f32) {
    let rect = Rect::from_center_size(centro, Vec2::splat(radio * 2.0));
    egui::Image::new((textura.id(), rect.size()))
        .corner_radius(CornerRadius::same(radio.min(255.0) as u8))
        .paint_at(ui, rect);
}

fn esfera_vacia(ui: &Ui, centro: Pos2, radio: f32, preset: Option<&Preset>) {
    disco_radial(
        ui,
        centro,
        radio,
        Color32::from_rgb(0x4a, 0x45, 0x3b),
        Color32::from_rgb(0x1c, 0x1c, 0x1a),
    );
    disco_radial(
        ui,
        centro - Vec2::splat(radio * 0.3),
        radio * 0.45,
        con_alfa(PERGAMINO, 60),
        Color32::TRANSPARENT,
    );
    let Some(inicial) = preset
        .and_then(|p| p.nombre.chars().next())
        .map(|c| c.to_uppercase().to_string())
    else {
        lira(ui, centro, radio * 1.1, con_alfa(PERGAMINO, 190));
        return;
    };
    ui.painter().text(
        centro,
        Align2::CENTER_CENTER,
        inicial,
        FontId::proportional(radio * 0.7),
        con_alfa(PERGAMINO, 200),
    );
}

fn medallon_central(
    ui: &mut Ui,
    centro: Pos2,
    preset: Option<&Preset>,
    icono: Option<TextureHandle>,
) {
    let radio = 86.0;
    disco_radial(
        ui,
        centro,
        radio * 1.9,
        con_alfa(BRONCE, 18),
        Color32::TRANSPARENT,
    );
    let pintor = ui.painter();
    let rayos = 28;
    for i in 0..rayos {
        let angulo = i as f32 / rayos as f32 * std::f32::consts::TAU;
        let largo = if i % 2 == 0 { 22.0 } else { 13.0 };
        let base = radio + 14.0;
        let punta = centro + Vec2::angled(angulo) * (base + largo);
        let lado = Vec2::angled(angulo + std::f32::consts::FRAC_PI_2) * 3.5;
        let raiz = centro + Vec2::angled(angulo) * base;
        pintor.add(egui::Shape::convex_polygon(
            vec![raiz + lado, punta, raiz - lado],
            con_alfa(BRONCE, 200),
            Stroke::NONE,
        ));
    }
    pintor.circle_filled(centro, radio + 11.0, FONDO_ABAJO);
    pintor.circle_stroke(
        centro,
        radio + 11.0,
        Stroke::new(1.2, con_alfa(BRONCE, 220)),
    );
    let cuentas = 36;
    for i in 0..cuentas {
        let angulo = i as f32 / cuentas as f32 * std::f32::consts::TAU;
        pintor.circle_filled(
            centro + Vec2::angled(angulo) * (radio + 5.5),
            1.8,
            con_alfa(BRONCE, 220),
        );
    }
    match &icono {
        Some(textura) => imagen_circular(ui, textura, centro, radio),
        None => esfera_vacia(ui, centro, radio, preset),
    }
    ui.painter()
        .circle_stroke(centro, radio, Stroke::new(1.0, con_alfa(BRONCE, 150)));
}

fn medallon(ui: &mut Ui, preset: &Preset, activo: bool, icono: Option<TextureHandle>) -> bool {
    let (rect, respuesta) = ui.allocate_exact_size(Vec2::new(70.0, 82.0), Sense::click());
    let radio = 26.0;
    let centro = Pos2::new(rect.center().x, rect.top() + radio + 4.0);
    if activo {
        disco_radial(
            ui,
            centro,
            radio * 1.9,
            con_alfa(BRONCE, 70),
            Color32::TRANSPARENT,
        );
    }
    ui.painter().circle_filled(centro, radio + 3.0, FONDO_ABAJO);
    match &icono {
        Some(textura) => imagen_circular(ui, textura, centro, radio),
        None => esfera_vacia(ui, centro, radio, Some(preset)),
    }
    let borde = match (activo, respuesta.hovered()) {
        (true, _) => Stroke::new(2.0, BRONCE),
        (false, true) => Stroke::new(1.5, con_alfa(BRONCE_CLARO, 200)),
        (false, false) => Stroke::new(1.0, con_alfa(PERGAMINO, 150)),
    };
    ui.painter().circle_stroke(centro, radio + 3.0, borde);
    let color = if activo { PERGAMINO } else { TEXTO_TENUE };
    let nombre = ui.painter().layout(
        preset.nombre.clone(),
        FontId::proportional(11.0),
        color,
        rect.width(),
    );
    let nombre = if nombre.rows.len() > 1 {
        let corto: String = preset.nombre.chars().take(10).collect();
        ui.painter()
            .layout_no_wrap(format!("{corto}…"), FontId::proportional(11.0), color)
    } else {
        nombre
    };
    let pos = Pos2::new(
        rect.center().x - nombre.size().x / 2.0,
        rect.bottom() - 14.0,
    );
    ui.painter().galley(pos, nombre, color);
    respuesta.on_hover_text(&preset.nombre).clicked()
}

fn barra_separada(ui: &mut Ui) {
    let mut barra = egui::style::ScrollStyle::solid();
    barra.bar_width = 8.0;
    barra.bar_inner_margin = 14.0;
    barra.dormant_handle_opacity = 0.35;
    ui.spacing_mut().scroll = barra;
}

fn carrusel(
    ui: &mut Ui,
    presets: &[Preset],
    vigente: Option<usize>,
    gui: &mut EstadoGui,
    params: &MusaParams,
    setter: &ParamSetter,
) {
    if presets.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(
                egui::RichText::new("Genera un preset con la app y pulsa Recargar")
                    .color(TEXTO_TENUE),
            );
        });
        return;
    }
    barra_separada(ui);
    egui::ScrollArea::horizontal()
        .id_salt("carrusel")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let ancho_total = presets.len() as f32 * 76.0;
                let margen = ((ui.available_width() - ancho_total) / 2.0).max(0.0);
                ui.add_space(margen);
                for (i, preset) in presets.iter().enumerate() {
                    let icono = gui.icono(ui.ctx(), &preset.id);
                    if medallon(ui, preset, vigente == Some(i), icono) {
                        setter.begin_set_parameter(&params.preset);
                        setter.set_parameter(&params.preset, i as i32);
                        setter.end_set_parameter(&params.preset);
                    }
                }
            });
        });
}

fn fijar_entrada(params: &MusaParams, setter: &ParamSetter, db: f32) {
    let db = db.clamp(0.0, 40.0);
    setter.begin_set_parameter(&params.entrada);
    setter.set_parameter(&params.entrada, db);
    setter.end_set_parameter(&params.entrada);
}

fn control_entrada(ui: &mut Ui, params: &MusaParams, setter: &ParamSetter) {
    ui.spacing_mut().item_spacing.x = 6.0;
    ui.label(
        egui::RichText::new("Entrada")
            .font(FontId::proportional(12.0))
            .color(TEXTO_TENUE),
    );
    let actual = params.entrada.value();
    if boton(ui, "−") {
        fijar_entrada(params, setter, actual - 3.0);
    }
    let (rect, respuesta) = ui.allocate_exact_size(Vec2::new(64.0, 22.0), Sense::hover());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("+{actual:.1} dB"),
        FontId::proportional(13.0),
        PERGAMINO,
    );
    if respuesta.hovered() {
        let rueda = ui.input(|e| e.raw_scroll_delta.y);
        if rueda != 0.0 {
            fijar_entrada(params, setter, actual + rueda.signum() * 0.5);
        }
    }
    if boton(ui, "+") {
        fijar_entrada(params, setter, actual + 3.0);
    }
}

fn chip(ui: &mut Ui, texto: &str, elegido: bool) -> bool {
    let (rect, respuesta) = ui.allocate_exact_size(Vec2::new(22.0, 15.0), Sense::click());
    let fondo = if elegido {
        con_alfa(BRONCE, 200)
    } else if respuesta.hovered() {
        con_alfa(PERGAMINO, 40)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), fondo);
    let color = if elegido { FONDO_ABAJO } else { TEXTO_TENUE };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        texto,
        FontId::proportional(9.0),
        color,
    );
    respuesta.clicked()
}

fn pedalera(
    ui: &mut Ui,
    activo: Option<&Preset>,
    params: &MusaParams,
    gui: &mut EstadoGui,
    setter: &ParamSetter,
) {
    let prendidos = crate::presets::encendidos(activo, params.modos());
    let separacion = 9.0;
    let ancho = (ui.available_width() - (PEDALES - 1) as f32 * separacion) / PEDALES as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = separacion;
        for (k, id) in ORDEN_CADENA.iter().enumerate() {
            let (rect, respuesta) = ui.allocate_exact_size(Vec2::new(ancho, 54.0), Sense::click());
            let respuesta = respuesta.on_hover_text("Clic para ajustar este pedal");
            if respuesta.clicked() {
                gui.editando = if gui.editando == Some(*id) {
                    None
                } else {
                    Some(*id)
                };
            }
            let encendido = prendidos[k];
            let elegido = gui.editando == Some(*id);
            let pintor = ui.painter();
            let relleno = match (encendido, respuesta.hovered()) {
                (true, true) => 52,
                (true, false) => 34,
                (false, true) => 26,
                (false, false) => 12,
            };
            pintor.rect_filled(rect, CornerRadius::same(6), con_alfa(PERGAMINO, relleno));
            let borde = if elegido {
                Stroke::new(1.8, BRONCE)
            } else {
                Stroke::new(1.0, con_alfa(PERGAMINO, if encendido { 130 } else { 55 }))
            };
            pintor.rect_stroke(rect, CornerRadius::same(6), borde, StrokeKind::Inside);
            let led = Pos2::new(rect.left() + 10.0, rect.top() + 16.0);
            if encendido {
                disco_radial(
                    ui,
                    led,
                    9.0,
                    con_alfa(BRONCE_CLARO, 120),
                    Color32::TRANSPARENT,
                );
                ui.painter().circle_filled(led, 3.5, PERGAMINO);
            } else {
                ui.painter().circle_filled(led, 3.0, APAGADO);
            }
            let color = if encendido { PERGAMINO } else { TEXTO_TENUE };
            ui.painter().text(
                Pos2::new(led.x + 8.0, led.y),
                Align2::LEFT_CENTER,
                NOMBRES_PEDALES[k],
                FontId::proportional(11.5),
                color,
            );

            let param = params.modo(*id);
            let actual = param.value();
            let fila = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.bottom() - 13.0),
                Vec2::new(70.0, 15.0),
            );
            let mut hijo = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(fila)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            hijo.spacing_mut().item_spacing.x = 2.0;
            for (texto, modo) in [
                ("auto", Modo::SegunPreset),
                ("on", Modo::Encendido),
                ("off", Modo::Apagado),
            ] {
                if chip(&mut hijo, texto, actual == modo) && actual != modo {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, modo);
                    setter.end_set_parameter(param);
                }
            }
        }
    });
}

fn editar_valor(
    params: &MusaParams,
    estado: &Estado,
    gui: &mut EstadoGui,
    indice: usize,
    id: PedalId,
    clave: &str,
    valor: f32,
) {
    if let Ok(mut presets) = params.presets.write() {
        if let Some(preset) = presets.get_mut(indice) {
            preset
                .pedales
                .entry(id)
                .or_insert_with(|| PedalConfig {
                    activo: false,
                    valores: BTreeMap::new(),
                })
                .valores
                .insert(clave.to_string(), valor);
        }
    }
    estado.ediciones.fetch_add(1, Ordering::Release);
    gui.recalibrar = Some((indice, Instant::now() + Duration::from_millis(350)));
    gui.sin_guardar = true;
}

fn recalibrar_pendiente(params: &MusaParams, estado: &Estado, gui: &mut EstadoGui) {
    let Some((indice, momento)) = gui.recalibrar else {
        return;
    };
    if Instant::now() < momento {
        return;
    }
    gui.recalibrar = None;
    let Some(preset) = params
        .presets
        .read()
        .ok()
        .and_then(|p| p.get(indice).cloned())
    else {
        return;
    };
    let nivel = calibrar(&preset);
    if let Ok(mut niveles) = params.compensaciones.write() {
        if let Some(n) = niveles.get_mut(indice) {
            *n = nivel;
        }
    }
    estado.ediciones.fetch_add(1, Ordering::Release);
}

fn guardar(
    params: &MusaParams,
    estado: &Estado,
    gui: &mut EstadoGui,
    setter: &ParamSetter,
    indice: usize,
) {
    let Some(mut preset) = params
        .presets
        .read()
        .ok()
        .and_then(|p| p.get(indice).cloned())
    else {
        return;
    };
    let prendidos = crate::presets::encendidos(Some(&preset), params.modos());
    for (k, id) in ORDEN_CADENA.iter().enumerate() {
        preset
            .pedales
            .entry(*id)
            .or_insert_with(|| PedalConfig {
                activo: false,
                valores: BTreeMap::new(),
            })
            .activo = prendidos[k];
    }
    musa_catalogo::validar(&mut preset.pedales);
    let carpeta = gui.carpeta(&preset);
    if let Err(error) = musa_catalogo::escribir_preset_atomico(&carpeta, &preset) {
        gui.avisar(format!("No se pudo guardar: {error}"));
        return;
    }
    if let Ok(mut presets) = params.presets.write() {
        if let Some(p) = presets.get_mut(indice) {
            *p = preset;
        }
    }
    for id in ORDEN_CADENA {
        let param = params.modo(id);
        if param.value() != Modo::SegunPreset {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, Modo::SegunPreset);
            setter.end_set_parameter(param);
        }
    }
    estado.ediciones.fetch_add(1, Ordering::Release);
    if let Some(p) = params
        .presets
        .read()
        .ok()
        .and_then(|p| p.get(indice).cloned())
    {
        gui.rutas.insert(p.id, carpeta.join("icono.png"));
    }
    gui.recalibrar = Some((indice, Instant::now()));
    recalibrar_pendiente(params, estado, gui);
    gui.sin_guardar = false;
    gui.avisar("Preset guardado");
}

fn barra(ui: &mut Ui, rect: Rect, spec: &ParamSpec, actual: f32) -> Option<f32> {
    let respuesta = ui
        .interact(
            rect,
            ui.id().with(("barra", spec.clave)),
            Sense::click_and_drag(),
        )
        .on_hover_text(spec.descripcion);
    let pista = Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 12.0, 5.0));
    let t = ajustes::posicion(spec, actual);
    let x = pista.left() + t * pista.width();
    let pintor = ui.painter();
    pintor.rect_filled(pista, CornerRadius::same(3), con_alfa(PERGAMINO, 45));
    pintor.rect_filled(
        Rect::from_min_max(pista.left_top(), Pos2::new(x, pista.bottom())),
        CornerRadius::same(3),
        con_alfa(BRONCE, 210),
    );
    let perilla = Pos2::new(x, pista.center().y);
    if respuesta.hovered() || respuesta.dragged() {
        disco_radial(
            ui,
            perilla,
            12.0,
            con_alfa(BRONCE_CLARO, 90),
            Color32::TRANSPARENT,
        );
    }
    ui.painter().circle_filled(perilla, 6.0, PERGAMINO);
    ui.painter()
        .circle_stroke(perilla, 6.0, Stroke::new(1.2, BRONCE));

    let nuevo = if respuesta.double_clicked() {
        Some(spec.defecto)
    } else if respuesta.clicked() || respuesta.dragged() {
        respuesta
            .interact_pointer_pos()
            .map(|pos| ajustes::desde_posicion(spec, (pos.x - pista.left()) / pista.width()))
    } else if respuesta.hovered() {
        let rueda = ui.input(|e| e.raw_scroll_delta.y);
        (rueda != 0.0).then(|| {
            ajustes::redondear(
                spec,
                actual + rueda.signum() * ajustes::incremento_rueda(spec),
            )
        })
    } else {
        None
    };
    nuevo.filter(|v| *v != actual)
}

fn selector(ui: &mut Ui, rect: Rect, spec: &ParamSpec, actual: f32) -> Option<f32> {
    let opciones = ajustes::opciones(spec.clave);
    let ancho = rect.width() / opciones.len().max(1) as f32;
    let mut nuevo = None;
    for (i, texto) in opciones.iter().enumerate() {
        let valor = spec.min + i as f32;
        let celda = Rect::from_min_size(
            rect.left_top() + Vec2::new(i as f32 * ancho, 0.0),
            Vec2::new(ancho - 3.0, rect.height()),
        );
        let respuesta = ui
            .interact(
                celda,
                ui.id().with(("selector", spec.clave, i)),
                Sense::click(),
            )
            .on_hover_text(spec.descripcion);
        let elegido = actual.round() == valor;
        let fondo = if elegido {
            con_alfa(BRONCE, 190)
        } else if respuesta.hovered() {
            con_alfa(PERGAMINO, 60)
        } else {
            con_alfa(PERGAMINO, 22)
        };
        let pintor = ui.painter();
        pintor.rect_filled(celda, CornerRadius::same(5), fondo);
        pintor.text(
            celda.center(),
            Align2::CENTER_CENTER,
            *texto,
            FontId::proportional(11.0),
            if elegido { FONDO_ABAJO } else { PERGAMINO },
        );
        if respuesta.clicked() && !elegido {
            nuevo = Some(valor);
        }
    }
    nuevo
}

#[allow(clippy::too_many_arguments)]
fn panel_edicion(
    ui: &mut Ui,
    zona: Rect,
    id: PedalId,
    actual: Option<(usize, &Preset)>,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
) {
    let pintor = ui.painter();
    pintor.rect_filled(zona, CornerRadius::same(10), con_alfa(FONDO_ABAJO, 215));
    pintor.rect_stroke(
        zona,
        CornerRadius::same(10),
        Stroke::new(1.0, con_alfa(BRONCE, 150)),
        StrokeKind::Inside,
    );
    let interior = zona.shrink2(Vec2::new(20.0, 12.0));
    let pedal = musa_catalogo::spec(id);
    ui.painter().text(
        interior.left_top() + Vec2::new(0.0, 11.0),
        Align2::LEFT_CENTER,
        format!("Ajustes · {}", pedal.nombre),
        FontId::proportional(14.0),
        BRONCE_CLARO,
    );

    let mut botones = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                Pos2::new(interior.right() - 240.0, interior.top()),
                Pos2::new(interior.right(), interior.top() + 24.0),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    botones.spacing_mut().item_spacing.x = 6.0;
    if boton(&mut botones, "Cerrar") {
        gui.editando = None;
    }
    if let Some((indice, _)) = actual {
        if boton(&mut botones, "Guardar") {
            guardar(params, estado, gui, setter, indice);
        }
    }
    let estado_texto = match &gui.aviso {
        Some((texto, momento)) if momento.elapsed() < Duration::from_secs(3) => {
            Some((texto.clone(), PERGAMINO))
        }
        _ if gui.sin_guardar => Some(("Cambios sin guardar".to_string(), BRONCE_CLARO)),
        _ => None,
    };
    if let Some((texto, color)) = estado_texto {
        botones.label(
            egui::RichText::new(texto)
                .font(FontId::proportional(11.0))
                .color(color),
        );
    }

    let Some((indice, preset)) = actual else {
        ui.painter().text(
            interior.center() + Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            "Elige un preset para ajustar sus pedales",
            FontId::proportional(12.0),
            TEXTO_TENUE,
        );
        return;
    };
    let valores = preset.pedales.get(&id).map(|c| &c.valores);
    let total = pedal.params.len().max(1) as f32;
    let separacion = 22.0;
    let ancho = ((interior.width() - (total - 1.0) * separacion) / total).min(170.0);
    let ocupado = ancho * total + separacion * (total - 1.0);
    let inicio = interior.center().x - ocupado / 2.0;
    let arriba = interior.top() + 52.0;
    for (n, spec) in pedal.params.iter().enumerate() {
        let actual = valores
            .and_then(|v| v.get(spec.clave))
            .copied()
            .unwrap_or(spec.defecto);
        let x = inicio + n as f32 * (ancho + separacion);
        let pintor = ui.painter();
        pintor.text(
            Pos2::new(x, arriba),
            Align2::LEFT_CENTER,
            spec.nombre,
            FontId::proportional(11.0),
            TEXTO_TENUE,
        );
        pintor.text(
            Pos2::new(x + ancho, arriba),
            Align2::RIGHT_CENTER,
            ajustes::formato(spec, actual),
            FontId::proportional(12.0),
            PERGAMINO,
        );
        let control = Rect::from_min_size(Pos2::new(x, arriba + 14.0), Vec2::new(ancho, 22.0));
        let nuevo = if spec.discreto {
            selector(ui, control, spec, actual)
        } else {
            barra(ui, control, spec, actual)
        };
        if let Some(valor) = nuevo {
            editar_valor(params, estado, gui, indice, id, spec.clave, valor);
        }
    }
}

fn vista(
    ui: &mut Ui,
    presets: &[Preset],
    vigente: Option<usize>,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
) {
    let marco = ui.max_rect();
    pintar_fondo(ui);
    let activo = vigente.and_then(|i| presets.get(i));

    let titulo_y = marco.top() + 14.0;
    ui.painter().text(
        Pos2::new(marco.center().x, titulo_y),
        Align2::CENTER_CENTER,
        espaciado("HARMONY MUSA"),
        FontId::proportional(15.0),
        PERGAMINO,
    );
    for lado in [-1.0, 1.0] {
        let x = marco.center().x + lado * 112.0;
        lira(ui, Pos2::new(x, titulo_y), 30.0, BRONCE);
    }
    let mut cabecera = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(
                marco.right_top() - Vec2::new(230.0, 0.0),
                Vec2::new(230.0, 30.0),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::TOP)),
    );
    cabecera.spacing_mut().item_spacing.x = 6.0;
    if boton(&mut cabecera, "Recargar") {
        gui.recargar(params, estado);
    }
    let gabinete = params.gabinete.value();
    let texto = if gabinete {
        "Gabinete: on"
    } else {
        "Gabinete: off"
    };
    if boton_alterno(&mut cabecera, texto, gabinete) {
        setter.begin_set_parameter(&params.gabinete);
        setter.set_parameter(&params.gabinete, !gabinete);
        setter.end_set_parameter(&params.gabinete);
    }
    let mut zona_entrada = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(
                marco.left_top(),
                Vec2::new(200.0, 30.0),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    control_entrada(&mut zona_entrada, params, setter);
    greca(ui, marco.left(), marco.right(), marco.top() + 40.0);

    let centro = Pos2::new(marco.center().x, marco.top() + 192.0);
    let icono = activo.and_then(|p| gui.icono(ui.ctx(), &p.id));
    medallon_central(ui, centro, activo, icono);

    let (nombre, descripcion) = activo
        .map(|p| (p.nombre.as_str(), p.descripcion.as_str()))
        .unwrap_or((
            "Sin preset",
            "Elige un preset o genera uno nuevo con la app",
        ));
    let y_nombre = centro.y + 150.0;
    ui.painter().text(
        Pos2::new(marco.center().x, y_nombre),
        Align2::CENTER_CENTER,
        nombre,
        FontId::proportional(20.0),
        PERGAMINO,
    );
    ui.painter().text(
        Pos2::new(marco.center().x, y_nombre + 25.0),
        Align2::CENTER_CENTER,
        descripcion,
        FontId::proportional(12.0),
        TEXTO_TENUE,
    );

    let zona_carrusel = Rect::from_min_max(
        Pos2::new(marco.left(), y_nombre + 50.0),
        Pos2::new(marco.right(), y_nombre + 160.0),
    );
    recalibrar_pendiente(params, estado, gui);
    match gui.editando {
        Some(id) => {
            let zona = Rect::from_min_max(
                Pos2::new(marco.left() + 6.0, y_nombre + 46.0),
                Pos2::new(marco.right() - 6.0, marco.bottom() - 84.0),
            );
            let actual = vigente.and_then(|i| presets.get(i).map(|p| (i, p)));
            panel_edicion(ui, zona, id, actual, gui, params, estado, setter);
        }
        None => {
            let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(zona_carrusel));
            carrusel(&mut hijo, presets, vigente, gui, params, setter);
        }
    }

    let y_cadena = marco.bottom() - 60.0;
    ui.painter().line_segment(
        [
            Pos2::new(marco.left(), y_cadena - 14.0),
            Pos2::new(marco.right(), y_cadena - 14.0),
        ],
        Stroke::new(1.0, con_alfa(PERGAMINO, 90)),
    );
    let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
        Pos2::new(marco.left(), y_cadena),
        marco.right_bottom(),
    )));
    pedalera(&mut hijo, activo, params, gui, setter);
}

pub fn crear(params: Arc<MusaParams>, estado: Arc<Estado>) -> Option<Box<dyn Editor>> {
    let params_build = params.clone();
    let estado_build = estado.clone();
    create_egui_editor(
        params.editor_state.clone(),
        EstadoGui::default(),
        move |ctx, gui| {
            let mut visuales = egui::Visuals::dark();
            visuales.panel_fill = Color32::TRANSPARENT;
            visuales.extreme_bg_color = FONDO_ABAJO;
            visuales.override_text_color = Some(PERGAMINO);
            ctx.set_visuals(visuales);
            gui.recargar(&params_build, &estado_build);
        },
        move |ctx, setter, gui| {
            let presets: Vec<Preset> = params.presets.read().map(|p| p.clone()).unwrap_or_default();
            let vigente = usize::try_from(estado.vigente.load(Ordering::Relaxed))
                .ok()
                .or_else(|| {
                    let elegido = params.preset.value().max(0) as usize;
                    (elegido < presets.len()).then_some(elegido)
                });
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(26)))
                .show(ctx, |ui| {
                    vista(ui, &presets, vigente, gui, &params, &estado, setter);
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        },
    )
}
