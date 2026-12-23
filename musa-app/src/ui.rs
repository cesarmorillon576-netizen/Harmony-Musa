use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use eframe::egui::{
    self, epaint::Mesh, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use ia_flujo::VozProceso;
use musa_catalogo::{listar_presets, Preset, ORDEN_CADENA};

use crate::config::AppConfig;
use crate::cronometro::{formatear, Cronometro};
use crate::generar::{generar_preset, Paso, Resultado, ServiciosReales};

const FONDO_ARRIBA: Color32 = Color32::from_rgb(0x26, 0x26, 0x23);
const FONDO_MEDIO: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1c);
const FONDO_ABAJO: Color32 = Color32::from_rgb(0x17, 0x17, 0x15);
const PERGAMINO: Color32 = Color32::from_rgb(0xd8, 0xcb, 0xb3);
const BRONCE: Color32 = Color32::from_rgb(0xc9, 0xa2, 0x6b);
const BRONCE_CLARO: Color32 = Color32::from_rgb(0xe3, 0xc2, 0x8f);
const TEXTO_TENUE: Color32 = Color32::from_rgb(0x9a, 0x91, 0x7f);

const PASOS: [(Paso, &str); 4] = [
    (Paso::Pensando, "Pensando"),
    (Paso::DibujandoIcono, "Dibujando icono"),
    (Paso::Guardando, "Guardando"),
    (Paso::Hablando, "Hablando"),
];

enum Mensaje {
    Paso(Paso),
    Fin(Result<Resultado, String>),
}

pub struct App {
    cfg: AppConfig,
    peticion: String,
    paso: Option<Paso>,
    canal: Option<Receiver<Mensaje>>,
    ultimo: Option<Resultado>,
    recien: bool,
    error: Option<String>,
    presets: Vec<(PathBuf, Preset)>,
    iconos: HashMap<PathBuf, Option<TextureHandle>>,
    por_borrar: Option<(PathBuf, String)>,
    audio: Option<(rodio::OutputStream, rodio::OutputStreamHandle)>,
    cronometro: Cronometro,
}

impl App {
    pub fn nueva(cfg: AppConfig, aviso_config: Option<String>) -> Self {
        let mut app = Self {
            cfg,
            peticion: String::new(),
            paso: None,
            canal: None,
            ultimo: None,
            recien: false,
            error: aviso_config,
            presets: Vec::new(),
            iconos: HashMap::new(),
            por_borrar: None,
            audio: None,
            cronometro: Cronometro::default(),
        };
        app.recargar();
        app
    }

    fn recargar(&mut self) {
        self.presets = listar_presets(&self.cfg.dir_presets());
        self.presets.reverse();
        self.iconos.clear();
    }

    fn generando(&self) -> bool {
        self.canal.is_some()
    }

    fn generar(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let cfg = self.cfg.clone();
        let peticion = self.peticion.trim().to_string();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let avisar = |p: Paso| {
                let _ = tx.send(Mensaje::Paso(p));
                ctx.request_repaint();
            };
            let mut servicios = ServiciosReales { cfg: &cfg.ia };
            let mut voz = VozProceso {
                cfg: cfg.ia.tts.clone(),
            };
            let resultado = generar_preset(
                &mut servicios,
                &mut voz,
                &cfg.dir_presets(),
                &peticion,
                &avisar,
            );
            let _ = tx.send(Mensaje::Fin(resultado));
            ctx.request_repaint();
        });
        self.canal = Some(rx);
        self.cronometro.iniciar(std::time::Instant::now());
        self.error = None;
        self.paso = Some(Paso::Pensando);
    }

    fn revisar_canal(&mut self) {
        let Some(rx) = &self.canal else {
            return;
        };
        let mut fin = None;
        loop {
            match rx.try_recv() {
                Ok(Mensaje::Paso(p)) => {
                    self.cronometro.marcar(p.clone(), std::time::Instant::now());
                    self.paso = Some(p);
                }
                Ok(Mensaje::Fin(r)) => {
                    fin = Some(r);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    fin = Some(Err(
                        "el proceso de generación se cerró de forma inesperada".to_string()
                    ));
                    break;
                }
            }
        }
        if let Some(resultado) = fin {
            self.canal = None;
            match resultado {
                Ok(r) => {
                    self.reproducir(r.aviso.clone());
                    self.ultimo = Some(r);
                    self.recien = true;
                    self.paso = Some(Paso::Listo);
                }
                Err(e) => {
                    self.error = Some(e);
                    self.paso = None;
                }
            }
            self.recargar();
        }
    }

    fn reproducir(&mut self, muestras: Option<Vec<f32>>) {
        let Some(muestras) = muestras else {
            return;
        };
        if self.audio.is_none() {
            self.audio = rodio::OutputStream::try_default().ok();
        }
        if let Some((_, salida)) = &self.audio {
            if let Ok(sink) = rodio::Sink::try_new(salida) {
                sink.append(rodio::buffer::SamplesBuffer::new(
                    1,
                    ia_flujo::FRECUENCIA_VOZ,
                    muestras,
                ));
                sink.detach();
            }
        }
    }

    fn icono(&mut self, ctx: &egui::Context, carpeta: &PathBuf) -> Option<TextureHandle> {
        if !self.iconos.contains_key(carpeta) {
            let textura = image::open(carpeta.join("icono.png")).ok().map(|img| {
                let img = img.to_rgba8();
                let tamano = [img.width() as usize, img.height() as usize];
                ctx.load_texture(
                    carpeta.display().to_string(),
                    ColorImage::from_rgba_unmultiplied(tamano, img.as_raw()),
                    TextureOptions::LINEAR,
                )
            });
            self.iconos.insert(carpeta.clone(), textura);
        }
        self.iconos.get(carpeta).cloned().flatten()
    }
}

fn fecha(creado: &str) -> String {
    let dia = creado.get(..10).unwrap_or(creado);
    let partes: Vec<&str> = dia.split('-').collect();
    match partes.as_slice() {
        [a, m, d] => format!("{d}/{m}/{a}"),
        _ => creado.to_string(),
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

fn greca(ui: &Ui, izquierda: f32, derecha: f32, y: f32) {
    let alto = 10.0;
    let paso = 20.0;
    let trazo = Stroke::new(1.4, con_alfa(PERGAMINO, 140));
    let pintor = ui.painter();
    let mut x = izquierda;
    while x + paso <= derecha {
        let puntos = vec![
            Pos2::new(x, y + alto),
            Pos2::new(x, y),
            Pos2::new(x + paso * 0.7, y),
            Pos2::new(x + paso * 0.7, y + alto * 0.65),
            Pos2::new(x + paso * 0.35, y + alto * 0.65),
            Pos2::new(x + paso * 0.35, y + alto * 0.3),
        ];
        pintor.add(egui::Shape::line(puntos, trazo));
        pintor.line_segment(
            [Pos2::new(x, y + alto), Pos2::new(x + paso, y + alto)],
            trazo,
        );
        x += paso;
    }
}

fn boton(ui: &mut Ui, texto: &str, activo: bool) -> bool {
    let galeria =
        ui.painter()
            .layout_no_wrap(texto.to_string(), FontId::proportional(15.0), PERGAMINO);
    let tamano = galeria.size() + Vec2::new(36.0, 16.0);
    let sentido = if activo {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, respuesta) = ui.allocate_exact_size(tamano, sentido);
    let fondo = match (activo, respuesta.hovered()) {
        (false, _) => con_alfa(PERGAMINO, 15),
        (true, true) => con_alfa(PERGAMINO, 75),
        (true, false) => con_alfa(PERGAMINO, 40),
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(16), fondo);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(16),
        Stroke::new(1.0, con_alfa(PERGAMINO, 200)),
        StrokeKind::Inside,
    );
    let color = if activo { PERGAMINO } else { TEXTO_TENUE };
    ui.painter()
        .galley(rect.center() - galeria.size() / 2.0, galeria, color);
    activo && respuesta.clicked()
}

fn medallon(ui: &Ui, centro: Pos2, radio: f32, textura: Option<&TextureHandle>, activo: bool) {
    if activo {
        ui.painter()
            .circle_filled(centro, radio * 1.35, con_alfa(BRONCE, 30));
    }
    ui.painter().circle_filled(centro, radio + 4.0, FONDO_ABAJO);
    match textura {
        Some(t) => {
            let rect = Rect::from_center_size(centro, Vec2::splat(radio * 2.0));
            egui::Image::new((t.id(), rect.size()))
                .corner_radius(CornerRadius::same(radio.min(255.0) as u8))
                .paint_at(ui, rect);
        }
        None => {
            ui.painter()
                .circle_filled(centro, radio, con_alfa(PERGAMINO, 120));
        }
    }
    let borde = if activo {
        Stroke::new(2.0, BRONCE)
    } else {
        Stroke::new(1.2, con_alfa(PERGAMINO, 180))
    };
    ui.painter().circle_stroke(centro, radio + 4.0, borde);
}

impl App {
    fn encabezado(&self, ui: &mut Ui) {
        let marco = ui.max_rect();
        ui.painter().text(
            Pos2::new(marco.center().x, marco.top() + 14.0),
            Align2::CENTER_CENTER,
            espaciado("ORÁCULO"),
            FontId::proportional(17.0),
            PERGAMINO,
        );
        greca(ui, marco.left(), marco.right(), marco.top() + 36.0);
        ui.add_space(78.0);
    }

    fn formulario(&mut self, ui: &mut Ui) {
        ui.label(
            egui::RichText::new("¿Cómo quieres que suene?")
                .font(FontId::proportional(16.0))
                .color(BRONCE_CLARO),
        );
        ui.add_space(10.0);
        let generando = self.generando();
        let editor = egui::TextEdit::multiline(&mut self.peticion)
            .hint_text("Por ejemplo: quiero un sonido espacial, como flotar entre estrellas")
            .desired_rows(3)
            .desired_width(ui.available_width() - 16.0)
            .margin(egui::Margin::symmetric(12, 10))
            .font(FontId::proportional(15.0))
            .interactive(!generando);
        ui.add(editor);
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let puede = !self.generando() && !self.peticion.trim().is_empty();
            if boton(ui, "Generar preset", puede) {
                self.generar(ui.ctx());
            }
            ui.add_space(14.0);
            self.progreso(ui);
        });
        let ahora = std::time::Instant::now();
        let linea = if self.generando() {
            self.cronometro
                .total(ahora)
                .map(|t| format!("Musa está componiendo tu sonido · {}", formatear(t)))
        } else {
            self.cronometro.resumen()
        };
        if let Some(linea) = linea {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(linea)
                    .font(FontId::proportional(12.0))
                    .color(TEXTO_TENUE),
            );
        }
        if let Some(error) = &self.error {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!("No se pudo generar: {error}")).color(BRONCE_CLARO),
            );
        }
    }

    fn progreso(&self, ui: &mut Ui) {
        let actual = self
            .paso
            .as_ref()
            .and_then(|p| PASOS.iter().position(|(q, _)| q == p));
        let terminado = self.paso == Some(Paso::Listo);
        for (i, (_, nombre)) in PASOS.iter().enumerate() {
            let (color, alfa) = match actual {
                _ if terminado => (BRONCE_CLARO, 255),
                Some(a) if i < a => (BRONCE_CLARO, 255),
                Some(a) if i == a => (PERGAMINO, 255),
                _ => (TEXTO_TENUE, 120),
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 18.0), Sense::hover());
            let punto = rect.center();
            if actual == Some(i) && !terminado {
                let fase = (ui.input(|e| e.time) * 3.0).sin() as f32 * 0.5 + 0.5;
                ui.painter()
                    .circle_filled(punto, 6.0 + fase * 2.0, con_alfa(BRONCE, 50));
            }
            ui.painter()
                .circle_filled(punto, 3.5, con_alfa(color, alfa));
            ui.label(
                egui::RichText::new(*nombre)
                    .font(FontId::proportional(13.0))
                    .color(con_alfa(color, alfa)),
            );
            ui.add_space(6.0);
        }
        if self.generando() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    fn resultado(&mut self, ui: &mut Ui) {
        let Some(r) = &self.ultimo else {
            return;
        };
        let carpeta = r.carpeta.clone();
        let preset = r.preset.clone();
        let tiene_aviso = r.aviso.is_some();
        let detalle = r.detalle.clone();
        let recien = self.recien;
        let textura = self.icono(ui.ctx(), &carpeta);
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 180.0), Sense::hover());
            medallon(ui, rect.center(), 70.0, textura.as_ref(), true);
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.add_space(18.0);
                ui.label(
                    egui::RichText::new(&preset.nombre)
                        .font(FontId::proportional(26.0))
                        .color(PERGAMINO),
                );
                ui.label(
                    egui::RichText::new(&preset.descripcion)
                        .font(FontId::proportional(14.0))
                        .color(TEXTO_TENUE),
                );
                if !preset.peticion_original.trim().is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "Pediste: «{}»",
                            preset.peticion_original.trim()
                        ))
                        .font(FontId::proportional(12.5))
                        .italics()
                        .color(con_alfa(TEXTO_TENUE, 200)),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for id in ORDEN_CADENA {
                        let Some(config) = preset.pedales.get(&id).filter(|c| c.activo) else {
                            continue;
                        };
                        let pedal = musa_catalogo::spec(id);
                        let detalle = pedal
                            .params
                            .iter()
                            .filter_map(|p| {
                                config.valores.get(p.clave).map(|v| {
                                    format!(
                                        "{}: {}",
                                        p.nombre,
                                        musa_catalogo::formatear_valor(p, *v)
                                    )
                                })
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        egui::Frame::NONE
                            .fill(con_alfa(PERGAMINO, 50))
                            .stroke(Stroke::new(1.0, con_alfa(PERGAMINO, 110)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(pedal.nombre).color(PERGAMINO))
                            })
                            .response
                            .on_hover_text(detalle);
                    }
                });
                ui.add_space(8.0);
                let pie = if recien {
                    "Ya está en el plugin: pulsa Recargar en Reaper".to_string()
                } else {
                    format!("Creado el {}", fecha(&preset.creado))
                };
                ui.label(
                    egui::RichText::new(pie)
                        .font(FontId::proportional(12.0))
                        .color(BRONCE_CLARO),
                );
                if let Some(detalle) = detalle {
                    ui.label(
                        egui::RichText::new(detalle)
                            .font(FontId::proportional(11.0))
                            .color(TEXTO_TENUE),
                    );
                }
                if tiene_aviso && boton(ui, "Escuchar aviso", true) {
                    let aviso = self.ultimo.as_ref().and_then(|r| r.aviso.clone());
                    self.reproducir(aviso);
                }
            });
        });
    }

    fn galeria(&mut self, ui: &mut Ui) {
        ui.add_space(26.0);
        let marco = ui.max_rect();
        let y = ui.cursor().top();
        ui.painter().line_segment(
            [Pos2::new(marco.left(), y), Pos2::new(marco.right(), y)],
            Stroke::new(1.0, con_alfa(PERGAMINO, 90)),
        );
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(espaciado(&format!("TUS PRESETS · {}", self.presets.len())))
                .font(FontId::proportional(12.0))
                .color(TEXTO_TENUE),
        );
        ui.add_space(10.0);
        let presets = self.presets.clone();
        let elegido = self.ultimo.as_ref().map(|r| r.carpeta.clone());
        egui::ScrollArea::horizontal()
            .id_salt("galeria")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (carpeta, preset) in &presets {
                        let textura = self.icono(ui.ctx(), carpeta);
                        let (rect, respuesta) =
                            ui.allocate_exact_size(Vec2::new(100.0, 124.0), Sense::click());
                        let centro = Pos2::new(rect.center().x, rect.top() + 46.0);
                        let marcado = elegido.as_ref() == Some(carpeta);
                        medallon(
                            ui,
                            centro,
                            34.0,
                            textura.as_ref(),
                            marcado || respuesta.hovered(),
                        );
                        let corto: String = preset.nombre.chars().take(13).collect();
                        ui.painter().text(
                            Pos2::new(rect.center().x, rect.bottom() - 16.0),
                            Align2::CENTER_CENTER,
                            corto,
                            FontId::proportional(12.0),
                            if marcado { BRONCE_CLARO } else { PERGAMINO },
                        );
                        let respuesta = respuesta.on_hover_text(format!(
                            "{}\nClic para ver · clic derecho para borrar",
                            preset.descripcion
                        ));
                        if respuesta.clicked() {
                            self.ultimo = Some(Resultado {
                                carpeta: carpeta.clone(),
                                preset: preset.clone(),
                                aviso: None,
                                detalle: None,
                            });
                            self.recien = false;
                        }
                        if respuesta.secondary_clicked() {
                            self.por_borrar = Some((carpeta.clone(), preset.nombre.clone()));
                        }
                    }
                });
            });
    }

    fn confirmar_borrado(&mut self, ctx: &egui::Context) {
        let Some((carpeta, nombre)) = self.por_borrar.clone() else {
            return;
        };
        let mut decision = None;
        egui::Window::new("Borrar preset")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!("¿Borrar «{nombre}»? No se puede deshacer."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if boton(ui, "Borrar", true) {
                        decision = Some(true);
                    }
                    if boton(ui, "Cancelar", true) {
                        decision = Some(false);
                    }
                });
            });
        match decision {
            Some(true) => {
                if let Err(e) = std::fs::remove_dir_all(&carpeta) {
                    self.error = Some(format!("No se pudo borrar «{nombre}»: {e}"));
                }
                if self.ultimo.as_ref().is_some_and(|r| r.carpeta == carpeta) {
                    self.ultimo = None;
                }
                self.por_borrar = None;
                self.recargar();
            }
            Some(false) => self.por_borrar = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.revisar_canal();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(40, 30)))
            .show(ctx, |ui| {
                pintar_fondo(ui);
                barra_separada(ui);
                egui::ScrollArea::vertical()
                    .id_salt("pagina")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.encabezado(ui);
                        self.formulario(ui);
                        self.resultado(ui);
                        self.galeria(ui);
                        ui.add_space(12.0);
                    });
            });
        self.confirmar_borrado(ctx);
    }
}

fn barra_separada(ui: &mut Ui) {
    let mut barra = egui::style::ScrollStyle::solid();
    barra.bar_width = 8.0;
    barra.bar_inner_margin = 14.0;
    barra.dormant_handle_opacity = 0.35;
    ui.spacing_mut().scroll = barra;
}

pub fn visuales() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = FONDO_ABAJO;
    v.window_fill = FONDO_ARRIBA;
    v.extreme_bg_color = FONDO_ABAJO;
    v.override_text_color = Some(PERGAMINO);
    v.selection.bg_fill = con_alfa(BRONCE, 110);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, con_alfa(PERGAMINO, 120));
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, BRONCE_CLARO);
    v.widgets.active.bg_stroke = Stroke::new(1.0, BRONCE);
    v.window_stroke = Stroke::new(1.0, PERGAMINO);
    v
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn resultado_de_prueba() -> Resultado {
        Resultado {
            carpeta: PathBuf::from("/tmp/no-existe"),
            preset: Preset {
                version: musa_catalogo::VERSION_PRESET,
                id: "id".into(),
                nombre: "Prueba".into(),
                descripcion: "x".into(),
                peticion_original: "x".into(),
                creado: "2026-11-08T00:00:00Z".into(),
                pedales: BTreeMap::new(),
                gabinete: Default::default(),
            },
            aviso: None,
            detalle: None,
        }
    }

    #[test]
    fn el_resultado_final_gana_aunque_el_hilo_ya_haya_terminado() {
        let mut app = App::nueva(AppConfig::por_defecto(), None);
        let (tx, rx) = channel();
        app.canal = Some(rx);
        tx.send(Mensaje::Fin(Ok(resultado_de_prueba()))).unwrap();
        drop(tx);
        app.revisar_canal();
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(
            app.ultimo.as_ref().map(|r| r.preset.nombre.as_str()),
            Some("Prueba")
        );
        assert!(!app.generando());
    }

    #[test]
    fn un_hilo_que_muere_sin_resultado_libera_la_app() {
        let mut app = App::nueva(AppConfig::por_defecto(), None);
        let (tx, rx) = channel();
        app.canal = Some(rx);
        tx.send(Mensaje::Paso(Paso::Pensando)).unwrap();
        drop(tx);
        app.revisar_canal();
        assert!(app.error.is_some());
        assert!(app.ultimo.is_none());
        assert!(!app.generando());
    }
}
