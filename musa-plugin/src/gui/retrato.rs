use std::collections::HashMap;

use nih_plug_egui::egui::{epaint::Primitive, Event, ImageData, Modifiers, PointerButton, Pos2, RawInput, Rect, TextureId};

use super::*;
use crate::dsp::Cadena;
use crate::presets::Aplicador;

struct Mudo;

impl GuiContext for Mudo {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn request_resize(&self) -> bool {
        false
    }
    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, _normalized: f32) {}
    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        unimplemented!()
    }
    fn set_state(&self, _state: PluginState) {}
}

struct Lamina {
    ancho: usize,
    alto: usize,
    puntos: Vec<[f32; 4]>,
}

struct Taller {
    ctx: Context,
    params: MusaParams,
    estado: Estado,
    gui: EstadoGui,
    vigente: Option<usize>,
    tamano: Vec2,
    laminas: HashMap<TextureId, Lamina>,
    eventos: Vec<Event>,
    reloj: f64,
}

impl Taller {
    fn nuevo(presets: Vec<Preset>, tamano: Vec2) -> Self {
        let ctx = Context::default();
        lienzo::instalar_letras(&ctx);
        ctx.set_visuals(egui::Visuals::light());
        let params = MusaParams::default();
        *params.presets.write().unwrap() = presets;
        let mut taller = Self {
            ctx,
            params,
            estado: Estado::default(),
            gui: EstadoGui::default(),
            vigente: Some(0),
            tamano,
            laminas: HashMap::new(),
            eventos: Vec::new(),
            reloj: 0.0,
        };
        taller.cuadro(0.016);
        taller
    }

    fn cuadro(&mut self, dt: f32) -> egui::FullOutput {
        self.reloj += f64::from(dt);
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.tamano)),
            time: Some(self.reloj),
            events: std::mem::take(&mut self.eventos),
            ..Default::default()
        };
        let presets = self.params.presets.read().unwrap().clone();
        let mut escena = std::mem::take(&mut self.gui.escena);
        escena.avanzar(dt);
        escena.escuchar(&self.estado);
        escena.mirar_publico(&self.estado, &self.params);
        let salida = self.ctx.clone().run(entrada, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                let setter = ParamSetter::new(&Mudo);
                escena::pintar(ui, &mut escena, &presets, self.vigente, &mut self.gui, &self.params, &self.estado, &setter);
            });
        });
        self.gui.escena = escena;
        for (id, delta) in &salida.textures_delta.set {
            let (w, h) = (delta.image.width(), delta.image.height());
            let puntos: Vec<[f32; 4]> = match &delta.image {
                ImageData::Color(i) => i.pixels.iter().map(|c| c.to_array().map(|v| f32::from(v) / 255.0)).collect(),
                ImageData::Font(i) => i.srgba_pixels(None).map(|c| c.to_array().map(|v| f32::from(v) / 255.0)).collect(),
            };
            match (delta.pos, self.laminas.get_mut(id)) {
                (Some([x, y]), Some(l)) => {
                    for fila in 0..h {
                        let a = (y + fila) * l.ancho + x;
                        l.puntos[a..a + w].copy_from_slice(&puntos[fila * w..(fila + 1) * w]);
                    }
                }
                _ => {
                    self.laminas.insert(*id, Lamina { ancho: w, alto: h, puntos });
                }
            }
        }
        salida
    }

    fn clic(&mut self, x: f32, y: f32) {
        let pos = Pos2::new(x, y);
        let boton = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.eventos.push(Event::PointerMoved(pos));
        self.cuadro(0.016);
        self.eventos.push(boton(true));
        self.cuadro(0.016);
        self.eventos.push(boton(false));
        self.cuadro(0.016);
        self.cuadro(0.4);
    }

    fn franja(&self, k: usize) -> (f32, f32) {
        let r = self
            .ctx
            .read_response(egui::Id::NULL)
            .map(|r| r.rect)
            .unwrap_or(Rect::from_min_size(Pos2::ZERO, self.tamano));
        let (y0, y1) = (196.0 + 14.0, r.height() - 26.0);
        let bh = (y1 - y0 - 17.0) / PEDALES as f32;
        ((26.0 + r.width() * 0.25 + r.width() - 26.0 - r.width() * 0.29) / 2.0, y0 + (k as f32 + 0.5) * bh)
    }

    fn retratar(&mut self, ruta: &str) {
        let (w, h) = (self.tamano.x as u32, self.tamano.y as u32);
        image::RgbImage::from_raw(w, h, self.revelar()).unwrap().save(ruta).unwrap();
    }

    fn revelar(&mut self) -> Vec<u8> {
        let salida = self.cuadro(0.0);
        let (w, h) = (self.tamano.x as usize, self.tamano.y as usize);
        let mut lienzo = vec![[0.0f32, 0.0, 0.0, 1.0]; w * h];
        for pieza in self.ctx.tessellate(salida.shapes, 1.0) {
            let Primitive::Mesh(malla) = pieza.primitive else { continue };
            let Some(lamina) = self.laminas.get(&malla.texture_id) else { continue };
            let corte = pieza.clip_rect;
            for t in malla.indices.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| malla.vertices[i as usize]);
                let area = (v[1].pos - v[0].pos).x * (v[2].pos - v[0].pos).y - (v[1].pos - v[0].pos).y * (v[2].pos - v[0].pos).x;
                if area.abs() < 1e-6 {
                    continue;
                }
                let min = |f: fn(Pos2) -> f32, a: f32| v.iter().map(|p| f(p.pos)).fold(f32::MAX, f32::min).max(a).max(0.0) as usize;
                let max = |f: fn(Pos2) -> f32, a: f32, tope: usize| (v.iter().map(|p| f(p.pos)).fold(f32::MIN, f32::max).min(a).ceil().max(0.0) as usize).min(tope);
                for y in min(|p| p.y, corte.min.y)..max(|p| p.y, corte.max.y, h) {
                    for x in min(|p| p.x, corte.min.x)..max(|p| p.x, corte.max.x, w) {
                        let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                        if !corte.contains(p) {
                            continue;
                        }
                        let lado = |a: Pos2, b: Pos2| ((b - a).x * (p - a).y - (b - a).y * (p - a).x) / area;
                        let (a, b, c) = (lado(v[1].pos, v[2].pos), lado(v[2].pos, v[0].pos), lado(v[0].pos, v[1].pos));
                        if a < 0.0 || b < 0.0 || c < 0.0 {
                            continue;
                        }
                        let uv = (v[0].uv.to_vec2() * a + v[1].uv.to_vec2() * b + v[2].uv.to_vec2() * c).to_pos2();
                        let (fx, fy) = (uv.x * lamina.ancho as f32 - 0.5, uv.y * lamina.alto as f32 - 0.5);
                        let muestra = |x: f32, y: f32| {
                            let x = (x.max(0.0) as usize).min(lamina.ancho - 1);
                            let y = (y.max(0.0) as usize).min(lamina.alto - 1);
                            lamina.puntos[y * lamina.ancho + x]
                        };
                        let (px, py) = (fx.floor(), fy.floor());
                        let (qx, qy) = (fx - px, fy - py);
                        let esquinas = [muestra(px, py), muestra(px + 1.0, py), muestra(px, py + 1.0), muestra(px + 1.0, py + 1.0)];
                        let color: [f32; 4] = std::array::from_fn(|k| {
                            let textura = (esquinas[0][k] * (1.0 - qx) + esquinas[1][k] * qx) * (1.0 - qy) + (esquinas[2][k] * (1.0 - qx) + esquinas[3][k] * qx) * qy;
                            let tono = f32::from(v[0].color.to_array()[k]) * a + f32::from(v[1].color.to_array()[k]) * b + f32::from(v[2].color.to_array()[k]) * c;
                            textura * tono / 255.0
                        });
                        let destino = &mut lienzo[y * w + x];
                        for k in 0..3 {
                            destino[k] = color[k] + destino[k] * (1.0 - color[3]);
                        }
                    }
                }
            }
        }
        lienzo.iter().flat_map(|p| [p[0], p[1], p[2]].map(|v| (v * 255.0).clamp(0.0, 255.0) as u8)).collect()
    }
}

fn presets_de_prueba() -> Vec<Preset> {
    ["Uno", "Dos", "Tres"].map(|n| musa_catalogo::preset_nuevo(n.into(), n.into(), "2026".into())).into()
}

#[test]
fn el_primer_clic_elige_y_el_segundo_prende() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1_100.0, 700.0));
    let activo = |t: &Taller| t.params.presets.read().unwrap()[0].pedales[&PedalId::Chorus].activo;
    let (x, y) = t.franja(5);
    t.clic(x, y);
    assert_eq!((t.gui.escena.elegido, activo(&t)), (5, false));
    t.clic(x, y);
    assert_eq!((t.gui.escena.elegido, activo(&t)), (5, true));
    assert!(t.gui.sin_guardar.contains_key("Uno"));
    t.clic(x, y);
    assert!(!activo(&t));
}

fn publicar(estado: &Estado, nivel: f32, parejo: bool) {
    estado.pulsos.publicar_entrada(nivel, parejo);
}

fn simular(t: &mut Taller, nivel: impl Fn(f32) -> f32, parejo: bool, desde: f32, segundos: f32) {
    let mut s = desde;
    while s < desde + segundos {
        publicar(&t.estado, nivel(s), parejo);
        for k in 0..PEDALES {
            t.estado.pulsos.publicar_pedal(k, [0.2 + 0.8 * (s * 3.0).fract(), 0.4, 0.5]);
        }
        t.cuadro(0.016);
        s += 0.016;
    }
}

#[test]
fn los_apagados_no_se_mueven() {
    let mut presets = presets_de_prueba();
    presets[0].pedales.get_mut(&PedalId::Eq).unwrap().activo = true;
    let mut t = Taller::nuevo(presets, Vec2::new(1_100.0, 700.0));
    t.esperar_mapas();
    let golpes = |s: f32| 0.6 * (-4.0 * (s % 0.5)).exp();
    let franja = |t: &mut Taller, k: usize| {
        let (cx, cy) = t.franja(k);
        let foto = t.revelar();
        let (mut trozo, medio) = (Vec::new(), 90);
        for y in cy as usize - 14..cy as usize + 14 {
            let a = (y * 1_100 + cx as usize - medio) * 3;
            trozo.extend_from_slice(&foto[a..a + medio * 6]);
        }
        trozo
    };
    simular(&mut t, golpes, false, 0.0, 2.0);
    let antes: Vec<_> = (0..PEDALES).map(|k| franja(&mut t, k)).collect();
    simular(&mut t, golpes, false, 2.0, 0.23);
    for (k, previa) in antes.iter().enumerate() {
        let quieta = franja(&mut t, k) == *previa;
        assert_eq!(quieta, !matches!(ORDEN_CADENA[k], PedalId::Puerta | PedalId::Eq), "{:?}", ORDEN_CADENA[k]);
    }
}

#[test]
fn el_siseo_parejo_no_mueve_nada() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(840.0, 600.0));
    simular(&mut t, |s| 0.12 * (1.0 + 0.1 * (s * 40.0).sin()), true, 0.0, 20.0);
    assert!(t.gui.escena.nivel() < 0.1, "{}", t.gui.escena.nivel());
    simular(&mut t, |_| 0.5, false, 20.0, 0.3);
    assert!(t.gui.escena.nivel() > 0.5);
}

#[test]
fn tocar_seguido_mueve_el_teatro_y_la_ganancia_se_nota() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(840.0, 600.0));
    let mut cadena = Cadena::completa();
    cadena.preparar(48_000.0, 800);
    let nota: Vec<f32> = crate::dsp::pruebas::cuerda(92.5, 0.5, 0.0, 8_000, 48_000.0).iter().map(|x| x * 0.04).collect();
    let mut tocar = |t: &mut Taller, db: f32, segundos: usize| {
        cadena.fijar_entrada_db(db);
        let (mut suma, mut minimo) = (0.0, f32::MAX);
        for n in 0..segundos * 60 {
            let mut a = nota[n % 10 * 800..][..800].to_vec();
            let mut b = a.clone();
            cadena.procesar(&mut a, &mut b);
            cadena.publicar(&t.estado.pulsos);
            t.cuadro(800.0 / 48_000.0);
            if n >= 60 {
                suma += t.gui.escena.nivel();
                minimo = t.gui.escena.nivel().min(minimo);
            }
        }
        (suma / (segundos * 60 - 60) as f32, minimo)
    };
    let (bajo, minimo) = tocar(&mut t, 0.0, 20);
    assert!(minimo > 0.2, "se durmió tocando: {minimo:.2}");
    let (alto, _) = tocar(&mut t, 13.0, 4);
    assert!(alto > bajo + 0.1, "con más ganancia {alto:.2}, antes {bajo:.2}");
}

#[test]
fn dibuja_en_cualquier_tamano_y_panel() {
    for (w, h) in [(300.0, 200.0), (640.0, 440.0), (840.0, 600.0), (1_366.0, 716.0), (2_560.0, 1_440.0)] {
        for presets in [Vec::new(), presets_de_prueba()] {
            let mut t = Taller::nuevo(presets, Vec2::new(w, h));
            if t.params.presets.read().unwrap().is_empty() {
                t.vigente = None;
            }
            for panel in [Panel::Pedal, Panel::Afinador, Panel::Ajustes, Panel::Nuevo] {
                t.gui.panel = panel;
                for k in 0..PEDALES {
                    t.gui.escena.elegido = k;
                    t.cuadro(0.05);
                }
            }
        }
    }
}

#[test]
fn los_valores_salen_cortos() {
    for (largo, breve) in [
        ("+30.0 dB", "+30"), ("+0.0 dB", "0"), ("-4.5 dB", "-4.5"), ("60 %", "60%"), ("100 %", "100%"), ("450 ms", "450 ms"),
        ("0.90 Hz", "0.9 Hz"), ("5.00 Hz", "5 Hz"), ("4.0:1", "4:1"), ("2.5:1", "2.5:1"), ("-12 octava", "-12"), ("+24 2 octavas", "+24"),
        ("0 unísono", "0"), ("+2", "+2"), ("Seno", "Seno"),
    ] {
        assert_eq!(escena::corto(largo), breve);
    }
    for (semitonos, nombre) in [(0, "Unísono"), (-5, "Cuarta"), (7, "Quinta"), (-12, "Octava"), (19, "8ª+5ª"), (24, "2 octavas")] {
        assert_eq!(escena::intervalo(semitonos), nombre);
    }
}

#[test]
#[ignore]
fn retratos() {
    let grabacion = std::env::var("MUSA_WAV").unwrap();
    let bytes = std::fs::read(grabacion).unwrap();
    let senal: Vec<f32> = bytes[44..].chunks_exact(4).map(|c| f32::from(i16::from_le_bytes([c[2], c[3]])) / 32_768.0).collect();
    let mut presets: Vec<Preset> = musa_catalogo::listar_presets(&dir_presets()).into_iter().map(|(_, p)| p).collect();
    let tren = presets.iter().position(|p| p.nombre == "Tren Loco").unwrap_or(0);
    let neon = presets.iter().position(|p| p.nombre.starts_with("Ne")).unwrap_or(1);
    let nombres = [
        "Limpio", "Blues", "Surf", "Funk", "Jazz", "Crunch", "Rock clásico", "Bajo", "Ambiente", "Balada", "Reggae", "Fuzz", "Metal", "Shimmer",
    ];
    for (p, nombre) in presets.iter_mut().zip(nombres.iter().cycle()) {
        p.nombre = nombre.to_string();
    }
    presets[tren].nombre = "Solo ochentero".into();
    let tamano = |v: &str| std::env::var(v).ok().and_then(|s| s.parse().ok());
    let mut t = Taller::nuevo(presets.clone(), Vec2::new(tamano("MUSA_W").unwrap_or(1_366.0), tamano("MUSA_H").unwrap_or(716.0)));
    t.gui.rutas = iconos::rutas_por_id(&dir_presets());
    for (id, ruta) in t.gui.rutas.clone() {
        if let Some(imagen) = iconos::leer(&ruta) {
            t.gui.iconos.insert(id.clone(), t.ctx.load_texture(id, imagen, egui::TextureOptions::LINEAR));
        }
    }
    t.estado.frecuencia.store(48_000.0, Ordering::Relaxed);
    t.vigente = Some(tren);
    t.gui.escena = Escena::default();
    let (mut cadena, mut aplicador) = (Cadena::completa(), Aplicador::default());
    cadena.preparar(48_000.0, 800);
    cadena.fijar_entrada_db(18.0);
    let mut tocar = |t: &mut Taller, desde: usize, cuadros: usize| {
        for n in 0..cuadros {
            aplicador.actualizar(&mut cadena, &presets, &[], t.vigente.unwrap(), t.params.modos());
            let i = desde + n * 800;
            let (mut a, mut b) = (senal[i..i + 800].to_vec(), senal[i..i + 800].to_vec());
            let fuerza = crate::dsp::db_a_ganancia(18.0);
            a.iter().for_each(|x| t.estado.escucha.escribir(x * fuerza));
            cadena.procesar(&mut a, &mut b);
            cadena.publicar(&t.estado.pulsos);
            t.cuadro(800.0 / 48_000.0);
        }
    };
    t.cuadro(0.0);
    t.esperar_mapas();
    tocar(&mut t, 48_000 * 8, 100);
    t.retratar("/tmp/musa-r1.png");
    t.vigente = Some(neon);
    t.gui.escena.elegido = 10;
    tocar(&mut t, 48_000 * 10, 13);
    t.retratar("/tmp/musa-r2.png");
    tocar(&mut t, 48_000 * 11, 60);
    t.gui.panel = Panel::Afinador;
    t.gui.afinador.actualizar(Some(111.0));
    t.gui.sin_guardar.insert(presets[neon].id.clone(), String::new());
    tocar(&mut t, 48_000 * 12, 40);
    t.retratar("/tmp/musa-r3.png");
}

fn punteo(cada_s: f32, segundos: f32) -> Vec<f32> {
    (0..(48_000.0 * segundos) as usize)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            0.25 * (-5.0 * (t % cada_s)).exp() * (std::f32::consts::TAU * 196.0 * t).sin()
        })
        .collect()
}

fn mirar(senal: &[f32], mut ver: impl FnMut(usize, &mut Escena, &Estado)) {
    let (mut escena, estado) = (Escena::default(), Estado::default());
    let mut cadena = Cadena::completa();
    cadena.preparar(48_000.0, 256);
    let mut tocado = 0;
    for cuadro in 1..=senal.len() / 800 {
        while (tocado + 1) * 256 <= cuadro * 800 {
            let mut a = senal[tocado * 256..][..256].to_vec();
            let mut b = a.clone();
            cadena.procesar(&mut a, &mut b);
            cadena.publicar(&estado.pulsos);
            tocado += 1;
        }
        escena.avanzar(1.0 / 60.0);
        escena.escuchar(&estado);
        ver(cuadro, &mut escena, &estado);
    }
}

fn valles_y_picos(trazo: &[f32]) -> (f32, f32) {
    trazo.iter().fold((f32::MAX, 0.0), |(a, b), v| (a.min(*v), b.max(*v)))
}

#[test]
fn la_vasija_responde_al_momento() {
    let mut senal = vec![0.0; 48_000];
    senal.extend(punteo(2.0, 1.0));
    let mut pedales = vec![Vec::new(); PEDALES];
    mirar(&senal, |_, escena, estado| {
        (0..PEDALES).for_each(|k| estado.pulsos.publicar_pedal(k, [1.0; 3]));
        for (k, trazo) in pedales.iter_mut().enumerate() {
            let g = escena.gesto(k, true, estado);
            trazo.push(match ORDEN_CADENA[k] {
                PedalId::Chorus | PedalId::Flanger | PedalId::Phaser => g.pulso[1],
                PedalId::Delay => g.ecos[0],
                _ => g.pulso[0],
            });
        }
    });
    let tarda = |trazo: &[f32]| {
        let (_, pico) = valles_y_picos(trazo);
        trazo.iter().position(|v| *v >= pico * 0.5).unwrap() as f32 * 1000.0 / 60.0 - 1000.0 + 1000.0 / 60.0
    };
    for (k, trazo) in pedales.iter().enumerate() {
        println!("{:?} {:.0} ms", ORDEN_CADENA[k], tarda(trazo));
        let tope = if ORDEN_CADENA[k] == PedalId::Reverb { 90.0 } else { 51.0 };
        assert!(tarda(trazo) <= tope, "{:?} {}", ORDEN_CADENA[k], tarda(trazo));
    }
}

#[test]
fn ocho_notas_por_segundo_se_ven_separadas() {
    let mut pulso = Vec::new();
    let k = ORDEN_CADENA.iter().position(|id| *id == PedalId::Octavador).unwrap();
    mirar(&punteo(0.125, 3.0), |cuadro, escena, estado| {
        let valor = escena.gesto(k, true, estado).pulso[0];
        if cuadro > 120 {
            pulso.push(valor);
        }
    });
    let (valle, pico) = valles_y_picos(&pulso);
    println!("pedal {valle:.2} a {pico:.2}");
    assert!(pico - valle > 0.1 * pico, "{valle} {pico}");
}

#[test]
fn los_paneles_conservan_su_opacidad_al_interrumpir_un_cambio() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(840.0, 600.0));
    let mut previa = [0.0; PEDALES + 3];
    previa[2] = 1.0;
    for cuadro in 0..90 {
        match cuadro {
            0 => t.gui.panel = Panel::Afinador,
            5 => t.gui.panel = Panel::Ajustes,
            8 => {
                t.gui.panel = Panel::Pedal;
                t.gui.escena.elegido = 9;
            }
            _ => {}
        }
        t.cuadro(1.0 / 60.0);
        let actual = std::array::from_fn(|i| t.gui.escena.suaves.valor("contenido", i));
        for (a, b) in previa.iter().zip(actual) {
            assert!((a - b).abs() < 0.10);
        }
        assert!((actual.iter().sum::<f32>() - 1.0).abs() < 0.001);
        previa = actual;
    }
    assert_eq!(previa[9], 1.0);
}

#[test]
fn la_cola_de_reverb_no_desaparece_en_un_cuadro() {
    let mut escena = Escena::default();
    let estado = Estado::default();
    let k = ORDEN_CADENA.iter().position(|id| *id == PedalId::Reverb).unwrap();
    publicar(&estado, 0.8, false);
    estado.pulsos.publicar_pedal(k, [0.8, 0.0, 0.0]);
    let mut anterior = 0.0;
    for cuadro in 0..180 {
        if cuadro == 100 {
            assert!(anterior > 0.7);
            estado.pulsos.publicar_pedal(k, [0.0; 3]);
        }
        escena.avanzar(1.0 / 60.0);
        escena.escuchar(&estado);
        let actual = escena.gesto(k, true, &estado).pulso[0];
        assert!(anterior - actual < 0.2);
        anterior = actual;
    }
    assert!(anterior < 0.001);
}

#[test]
fn la_curva_nunca_se_pasa() {
    assert!((0..=1_000_000).all(|i| (0.0..=1.0).contains(&super::lienzo::curva(i as f32 / 1e6))));
}

#[test]
fn lo_que_trae_el_oraculo_no_pisa_ediciones() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(840.0, 600.0));
    t.params.presets.write().unwrap()[0].gabinete = Gabinete::Bajo;
    t.gui.sin_guardar.insert("Uno".into(), "Uno".into());
    let traido = musa_catalogo::preset_nuevo("Dos".into(), "x".into(), "2026".into());
    let i = oraculo::agregar_sonido(&mut t.gui, &t.params, &t.estado, dir.path(), traido, 3.5).unwrap();
    let lista = t.params.presets.read().unwrap();
    assert_eq!((i, lista[0].gabinete, lista[3].nombre.as_str()), (3, Gabinete::Bajo, "Dos 2"));
    assert_eq!(*t.params.compensaciones.read().unwrap(), [0.0, 0.0, 0.0, 3.5]);
    assert!(t.gui.sin_guardar.contains_key("Uno") && dir.path().join("dos-2/icono.png").exists());
}

#[test]
#[ignore]
fn retratos_del_oraculo() {
    let tamano = |v: &str, d: f32| std::env::var(v).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(tamano("MUSA_W", 1_100.0), tamano("MUSA_H", 700.0)));
    let ia = ia_flujo::chat::IaLocal {
        nombre: "Ollama",
        protocolo: ia_flujo::chat::Protocolo::Ollama,
        url: "u".into(),
        modelos: vec!["hf.co/LiquidAI/LFM3-1.7B-GGUF:Q4_0".into(), "qwen:4b".into()],
    };
    t.gui.oraculo.locales = Some(vec![ia]);
    t.gui.panel = Panel::Nuevo;
    let reposar = |t: &mut Taller| (0..120).for_each(|_| drop(t.cuadro(0.016)));
    reposar(&mut t);
    t.retratar("/tmp/musa-o1.png");
    t.gui.oraculo.peticion = "Un lead con distorsión, espacioso, para solear toda la noche".into();
    t.gui.oraculo.desde = Some(Instant::now());
    t.gui.oraculo.pensando = Some(Tarea::lanzar(|| {
        std::thread::sleep(Duration::from_secs(60));
        Err(String::new())
    }));
    reposar(&mut t);
    t.retratar("/tmp/musa-o2.png");
    t.gui.oraculo.pensando = None;
    t.gui.panel = Panel::Ajustes;
    reposar(&mut t);
    t.retratar("/tmp/musa-o3.png");
    t.gui.oraculo.ajustes.fuente = crate::oraculo::Fuente::Clave;
    t.gui.oraculo.ajustes.servicio = "Otro".into();
    reposar(&mut t);
    t.retratar("/tmp/musa-o4.png");
}

#[test]
#[ignore = "necesita una IA local"]
fn pide_y_aparece_el_preset() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1_100.0, 700.0));
    let setter = ParamSetter::new(&Mudo);
    t.clic(971.0, 31.0);
    assert!(t.gui.panel == Panel::Nuevo);
    let esperar = |t: &mut Taller, listo: fn(&Taller) -> bool| {
        for _ in 0..1_200 {
            t.gui.oraculo.atender();
            oraculo::recibir_sonido(&mut t.gui, &t.params, &t.estado, &setter);
            t.cuadro(0.016);
            if listo(t) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("no respondió");
    };
    esperar(&mut t, |t| t.gui.oraculo.locales.is_some());
    t.clic(910.0, 400.0);
    t.eventos.push(Event::Text("surf con mucho eco".into()));
    t.cuadro(0.016);
    assert_eq!(t.gui.oraculo.peticion, "surf con mucho eco");
    t.clic(910.0, 474.0);
    assert!(t.gui.oraculo.pensando.is_some());
    esperar(&mut t, |t| t.gui.oraculo.pensando.is_none());
    let lista = t.params.presets.read().unwrap();
    println!("{:?} {}", t.gui.aviso, lista.last().unwrap().nombre);
    assert_eq!(lista.len(), 4);
    assert!(lista[3].pedales[&PedalId::Reverb].activo && lista[3].peticion_original == "surf con mucho eco");
    assert_eq!(musa_catalogo::listar_presets(&dir_presets()).len(), 1);
    assert!(t.gui.panel == Panel::Pedal);
}

#[test]
fn todos_los_tipos_se_ven_y_se_eligen_con_un_clic() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1_100.0, 700.0));
    let k = ORDEN_CADENA.iter().position(|id| *id == PedalId::Overdrive).unwrap();
    t.gui.escena.elegido = k;
    t.cuadro(0.4);
    let (x, w) = (1_100.0 - 26.0 - 319.0, 319.0);
    for modo in [5, 0, 4, 1, 3, 2] {
        t.clic(x + w * ((modo % 3) as f32 + 0.5) / 3.0, 196.0 + 54.0 + 36.0 * ((modo / 3) as f32 + 0.5));
        assert_eq!(t.params.presets.read().unwrap()[0].pedales[&PedalId::Overdrive].valores["modo"], modo as f32);
    }
}

#[test]
#[ignore]
fn retratos_de_tipos() {
    for (w, h) in [(1_100.0, 700.0), (840.0, 600.0)] {
        for id in [PedalId::Overdrive, PedalId::Reverb, PedalId::Delay, PedalId::Octavador, PedalId::Tremolo] {
            let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(w, h));
            t.gui.escena.elegido = ORDEN_CADENA.iter().position(|i| *i == id).unwrap();
            (0..60).for_each(|_| drop(t.cuadro(0.016)));
            t.retratar(&format!("/tmp/anim/t-{w}-{id:?}.png"));
        }
    }
}

#[test]
#[ignore]
fn retratos_en_ingles() {
    assert_eq!(tr("Puerta"), "Gate", "corre con MUSA_INGLES=1");
    for (w, h) in [(1_100.0, 700.0), (640.0, 440.0)] {
        for (k, id) in ORDEN_CADENA.iter().enumerate() {
            let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(w, h));
            t.gui.escena.elegido = k;
            t.gui.sin_guardar.insert("Uno".into(), "Uno".into());
            (0..60).for_each(|_| drop(t.cuadro(0.016)));
            t.retratar(&format!("/tmp/anim/en-{w}-{k:02}-{id:?}.png"));
        }
        let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(w, h));
        for (nombre, panel) in [("nuevo", Panel::Nuevo), ("afinador", Panel::Afinador), ("ajustes", Panel::Ajustes)] {
            t.gui.panel = panel;
            (0..60).for_each(|_| drop(t.cuadro(0.016)));
            t.retratar(&format!("/tmp/anim/en-{w}-{nombre}.png"));
        }
        t.gui.panel = Panel::Pedal;
        t.boton_gabinete();
        (0..30).for_each(|_| drop(t.cuadro(0.016)));
        t.retratar(&format!("/tmp/anim/en-{w}-gabinetes.png"));
    }
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1_100.0, 700.0));
    t.gui.panel = Panel::Ajustes;
    (0..60).for_each(|_| drop(t.cuadro(0.016)));
    t.clic(1_068.0, 226.0);
    assert_eq!((tr("Puerta"), idioma::actual()), ("Puerta", Idioma::Es));
    assert_eq!(std::fs::read_to_string(crate::solo::carpeta_config().join("interfaz.json")).unwrap(), r#"{"idioma":"es"}"#);
}

const TAMANOS_GABINETE: [(u32, u32); 6] = [(640, 440), (840, 600), (1100, 600), (1100, 700), (1366, 716), (2560, 1440)];

impl Taller {
    fn boton_gabinete(&mut self) {
        let z = escena::escala(self.tamano.x, self.tamano.y);
        let h = if self.tamano.y / z < 640.0 { 92.0 } else { 120.0 };
        let m = if self.tamano.x / z < 900.0 { 16.0 } else { 26.0 };
        self.clic((m + h * 0.72 + 60.0) * z, (54.0 + h * 0.76) * z);
    }

    fn zona_gabinete(&self, nombre: &str) -> Rect {
        self.ctx.read_response(egui::Id::new("selector de gabinetes").with(nombre)).unwrap().rect
    }

    fn tecla(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.eventos.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            self.cuadro(0.016);
        }
    }
}

#[test]
fn gabinetes_caben_y_se_eligen() {
    for (w, h) in TAMANOS_GABINETE {
        let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(w as f32, h as f32));
        t.boton_gabinete();
        let pantalla = Rect::from_min_size(Pos2::ZERO, t.tamano);
        assert!(pantalla.contains_rect(t.zona_gabinete("papel")));
        for g in Gabinete::GUITARRA.into_iter().chain(Gabinete::BAJO).chain([Gabinete::Apagado]) {
            let r = t.zona_gabinete(g.nombre());
            assert!(pantalla.contains_rect(r) && r.height() >= 31.99);
            t.clic(r.center().x, r.center().y);
            assert_eq!(t.params.presets.read().unwrap()[0].gabinete, g);
            assert!(t.gui.escena.selector.is_some());
        }
        let pos = t.zona_gabinete("Off").min + Vec2::splat(2.0);
        let imagen = t.revelar();
        let i = 3 * (pos.y as usize * w as usize + pos.x as usize);
        assert!(imagen[i..i + 3].iter().zip(lienzo::GRANATE.to_array()).all(|(a, b)| a.abs_diff(b) <= 1));
    }
}

#[test]
fn gabinetes_capturan_el_teclado_y_el_clic_exterior() {
    let presets = (0..30).map(|i| musa_catalogo::preset_nuevo(i.to_string(), i.to_string(), "2026".into())).collect();
    let mut t = Taller::nuevo(presets, Vec2::new(1100.0, 700.0));
    t.boton_gabinete();
    let rueda = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, -72.0), modifiers: Modifiers::NONE };
    t.eventos.push(Event::PointerMoved(Pos2::new(60.0, 300.0)));
    t.eventos.push(rueda.clone());
    t.cuadro(0.12);
    assert_eq!(t.gui.escena.suaves.valor("lista", 0), 0.0);
    for (tecla, g) in [(egui::Key::ArrowDown, Gabinete::Abierto), (egui::Key::ArrowRight, Gabinete::BajoPegada),
        (egui::Key::ArrowUp, Gabinete::Bajo), (egui::Key::ArrowLeft, Gabinete::Guitarra)] {
        t.tecla(tecla);
        assert_eq!(t.params.presets.read().unwrap()[0].gabinete, g);
    }
    t.tecla(egui::Key::Escape);
    assert!(t.gui.escena.selector.is_none());
    t.cuadro(0.016);
    t.eventos.push(rueda);
    t.cuadro(0.12);
    assert!(t.gui.escena.suaves.valor("lista", 0) > 0.0);
    t.tecla(egui::Key::ArrowDown);
    assert_eq!(t.params.presets.read().unwrap()[0].gabinete, Gabinete::Guitarra);
    t.boton_gabinete();
    t.boton_gabinete();
    assert!(t.gui.escena.selector.is_none());
    t.boton_gabinete();
    t.clic(971.0, 31.0);
    assert!(t.gui.escena.selector.is_none() && t.gui.panel == Panel::Pedal);
    for vigente in [Some(1), None] {
        t.boton_gabinete();
        assert!(t.gui.escena.selector.is_some(), "Al cambiar a {vigente:?}");
        t.vigente = vigente;
        t.cuadro(0.016);
        assert!(t.gui.escena.selector.is_none());
    }
}

#[test]
#[ignore]
fn retratos_de_gabinetes() {
    for (w, h) in TAMANOS_GABINETE {
        let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(w as f32, h as f32));
        t.boton_gabinete();
        for g in Gabinete::GUITARRA.into_iter().chain(Gabinete::BAJO).chain([Gabinete::Apagado]) {
            let p = t.zona_gabinete(g.nombre()).center();
            t.clic(p.x, p.y);
            t.retratar(&format!("/tmp/anim/gab-{w}x{h}-{g:?}.png"));
        }
    }
}

fn modelo(w: u32, h: u32) -> Taller {
    let nombres = ["Funk", "Jazz", "Crunch", "Rock clásico", "Bajo", "Ambiente", "Solo ochentero", "Reggae", "Fuzz", "Metal", "Shimmer", "Limpio", "Blues"];
    let mut presets = nombres.map(|n| musa_catalogo::preset_nuevo(n.into(), n.into(), "2026".into()));
    let solo = &mut presets[6];
    solo.gabinete = Gabinete::Brillante;
    for k in [2, 3, 4, 6, 9, 10, 11] {
        solo.pedales.get_mut(&ORDEN_CADENA[k]).unwrap().activo = true;
    }
    let valores = &mut solo.pedales.get_mut(&PedalId::Overdrive).unwrap().valores;
    for (clave, valor) in [("ganancia_db", 30.0), ("tono", 0.55), ("modo", 5.0), ("medios_db", 4.0)] {
        valores.insert(clave.into(), valor);
    }

    let mut t = Taller::nuevo(presets.into(), Vec2::new(w as f32, h as f32));

    t.vigente = Some(6);
    t.gui.escena = Escena::default();
    for nombre in nombres {
        let imagen = iconos::dibujar(nombre);
        let lado = imagen.width() as usize;
        let mapa = egui::ColorImage::from_rgb([lado, lado], imagen.as_raw());
        t.gui.iconos.insert(nombre.into(), t.ctx.load_texture(nombre, mapa, egui::TextureOptions::LINEAR));
    }
    t.cuadro(0.016);

    simular(&mut t, |_| 0.82, false, 0.0, 0.35);
    t
}

impl Taller {
    fn esperar_mapas(&mut self) {
        let inicio = Instant::now();
        while self.gui.texturas.trabajando() {
            assert!(inicio.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(5));
            self.cuadro(0.0);
        }
    }
}

#[test]
#[ignore]
fn muestra() {
    std::fs::create_dir_all("/tmp/musa-muestra").unwrap();
    let mut t = modelo(1366, 716);
    for (w, h) in [(1366, 716), (840, 600), (2560, 1440)] {
        t.tamano = Vec2::new(w as f32, h as f32);
        t.cuadro(0.0);
        t.esperar_mapas();
        let nombre = if w == 1366 { "despues".to_owned() } else { format!("{w}x{h}") };
        t.retratar(&format!("/tmp/musa-muestra/{nombre}.png"));
        let m = t.gui.texturas.listo.as_ref().unwrap();
        let bytes = [&m.papel, &m.teatro[0], &m.teatro[1], &m.barro, &m.barniz, &m.torno].iter().map(|t| t.byte_size()).sum::<usize>();
        let mut coste = [vec![], vec![]];
        for i in 0..240 {
            t.gui.texturas.plano = i % 2 == 0;
            let inicio = Instant::now();
            let salida = t.cuadro(1.0 / 60.0);
            t.ctx.tessellate(salida.shapes, 1.0);
            coste[i % 2].push(inicio.elapsed().as_secs_f64() * 1000.0);
        }
        let [plano, con] = coste.map(|mut v| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        });
        println!("{w}x{h} {bytes} bytes. Mediana plana {plano:.3} ms, texturas {con:.3} ms, diferencia {:.3} ms", con - plano);
    }
}

#[test]
fn relevo_sin_textos_encimados() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1100.0, 700.0));
    let delay = ORDEN_CADENA.iter().position(|id| *id == PedalId::Delay).unwrap();
    for n in 0..45 {
        if [0, 2, 8, 10, 21].contains(&n) {
            t.gui.escena.elegido = if t.gui.escena.elegido == 2 { delay } else { 2 };
            t.vigente = Some((t.vigente.unwrap() + 1) % 3);
        }
        let cuadro = t.cuadro(1.0 / 60.0);
        let mut panel = Vec::new();
        let mut titulo = Vec::new();
        for forma in &cuadro.shapes {
            if let egui::Shape::Text(t) = &forma.shape {
                if t.pos.x >= 750.0 && (190.0..230.0).contains(&t.pos.y) {
                    panel.push(t.galley.text());
                }
                if t.pos.x >= 140.0 && t.pos.x < 220.0 && (60.0..110.0).contains(&t.pos.y) {
                    titulo.push(t.galley.text());
                }
            }
        }
        assert!(panel.len() <= 1 && titulo.len() <= 1, "{n} {panel:?} {titulo:?}");
        if n >= 30 {
            assert_eq!(panel, ["Delay"]);
            assert_eq!(titulo, ["Tres"]);
        }
    }
}

#[test]
fn pincelada_reversible() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1100.0, 700.0));
    let mut pintar = |activo| {
        t.params.presets.write().unwrap()[0].pedales.get_mut(&PedalId::Chorus).unwrap().activo = activo;
        t.cuadro(1.0 / 60.0);
        t.gui.escena.suaves.valor("franja", 5)
    };
    let ida: Vec<_> = (0..7).map(|_| pintar(true)).collect();
    assert!(ida[0] > 0.0 && ida[6] < 1.0);
    for valor in ida[..6].iter().rev() {
        assert!((pintar(false) - valor).abs() < 1e-5);
    }
    for activo in [true, false] {
        let mut v = 0.0;
        for _ in 0..12 {
            v = pintar(activo);
        }
        assert_eq!(v, activo as u8 as f32);
    }
}

#[test]
fn foco_de_teclado_y_paso_de_perilla() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1100.0, 700.0));
    t.esperar_mapas();
    let valor = |t: &Taller| t.params.presets.read().unwrap()[0].pedales[&PedalId::Overdrive].valores["ganancia_db"];
    let previo = valor(&t);
    for _ in 0..60 {
        t.tecla(egui::Key::Tab);
        let Some(r) = t.ctx.memory(|m| m.focused()).and_then(|id| t.ctx.read_response(id)) else { continue };
        if r.rect.center().x < 750.0 || r.rect.top() < 315.0 {
            continue;
        }
        let id = r.id;
        let foto = t.revelar();
        t.tecla(egui::Key::ArrowUp);
        assert_eq!(valor(&t), previo + 0.5);
        assert_eq!(t.ctx.memory(|m| m.focused()), Some(id));
        t.tecla(egui::Key::ArrowLeft);
        assert_eq!(valor(&t), previo);
        t.eventos.push(Event::PointerMoved(Pos2::new(1.0, 1.0)));
        let sin = t.revelar();
        let mut distintos = 0;
        for y in r.rect.top() as usize..r.rect.bottom() as usize {
            for x in r.rect.left() as usize..r.rect.right() as usize {
                let k = (y * 1100 + x) * 3;
                distintos += usize::from(foto[k..k + 3] != sin[k..k + 3]);
            }
        }
        assert!(distintos > 50);
        return;
    }
    panic!("Tab no alcanzó la perilla");
}

#[test]
#[ignore]
fn secuencias() {
    let mut t = modelo(1366, 716);
    t.esperar_mapas();
    publicar(&t.estado, 0.0, false);
    t.cuadro(0.5);
    for (nombre, n) in [("pedal", 15), ("barniz", 32), ("giro", 32)] {
        let carpeta = format!("/tmp/musa-muestra/{nombre}");
        std::fs::create_dir_all(&carpeta).unwrap();
        t.gui.escena.elegido = if nombre == "barniz" { 5 } else { 2 };
        t.eventos.push(Event::PointerGone);
        t.cuadro(1.0);
        t.cuadro(0.01);
        for i in 0..n {
            let pos = match nombre {
                "pedal" => t.franja(9).into(),
                "barniz" => t.franja(5).into(),
                _ => Pos2::new(1009.0, 386.0 + (i - 2).clamp(0, 12) as f32 * 7.0),
            };
            t.eventos.push(Event::PointerMoved(pos));
            let fin = if nombre == "giro" { 15 } else { 2 };
            if i == 1 || i == fin || (nombre == "barniz" && (i == 17 || i == 18)) {
                t.eventos.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: i == 1 || i == 17, modifiers: Modifiers::NONE });
            }
            if nombre == "giro" && i == 17 {
                t.vigente = Some(7);
            }
            t.cuadro(1.0 / 60.0);
            if nombre == "pedal" && i == 4 {
                assert_eq!(t.gui.escena.elegido, 9);
            }
            if nombre == "barniz" && [7, 26].contains(&i) {
                assert_eq!(t.params.presets.read().unwrap()[6].pedales[&PedalId::Chorus].activo, i == 7);
            }
            if nombre == "giro" && i == 16 {
                assert!(t.params.presets.read().unwrap()[6].pedales[&PedalId::Overdrive].valores["ganancia_db"] < 20.0);
            }
            let ruta = format!("{carpeta}/{i:03}.png");
            if std::env::var("MUSA_TOMA").is_ok_and(|toma| !ruta.contains(&toma)) {
                continue;
            }
            t.retratar(&ruta);
        }
    }
}

#[test]
fn la_lista_de_modelos_se_recorre_con_la_rueda() {
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(1_100.0, 600.0));
    t.gui.oraculo.con_modelos((0..12).map(|k| format!("modelo-{k:02}")).collect());
    t.gui.panel = Panel::Ajustes;
    (0..60).for_each(|_| drop(t.cuadro(0.016)));
    let rodar = |t: &mut Taller, y: f32| {
        t.eventos.push(Event::PointerMoved(Pos2::new(900.0, y)));
        t.cuadro(0.016);
        t.eventos.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, -900.0), modifiers: Modifiers::NONE });
        t.cuadro(0.016);
        t.gui.oraculo.corrido
    };
    assert_eq!(rodar(&mut t, 200.0), 0.0);
    let corrido = rodar(&mut t, 460.0);
    if std::env::var_os("MUSA_FOTO").is_some() {
        t.retratar("/tmp/rev/modelos.png");
    }
    assert_eq!(corrido, 9.0);
}

fn con_aparatos(w: f32, h: f32, entradas: usize, salidas: usize) -> Taller {
    let lista = |tipo: &str, n: usize| -> Vec<_> {
        (0..n).map(|i| crate::solo::Dispositivo { nodo: format!("{tipo}{i}"), nombre: format!("Interfaz {} {tipo}", i + 1), puertos: Vec::new() }).collect()
    };
    let mut t = Taller::nuevo(presets_de_prueba(), Vec2::new(w, h));
    t.gui.solo = Some(SoloGui {
        ajustes: crate::solo::AjustesSolo { entrada: Some(format!("entrada{}", entradas - 1)), salida: Some("salida0".into()), ..Default::default() },
        vigia: Default::default(),
        informe: crate::vigia::Informe { entradas: lista("entrada", entradas), salidas: lista("salida", salidas), ..Default::default() },
        escribir: None,
    });
    t.gui.panel = Panel::Ajustes;
    (0..60).for_each(|_| drop(t.cuadro(0.016)));
    t
}

fn renglones_de_audio(t: &mut Taller) -> Vec<(String, f32)> {
    fn buscar(forma: &egui::Shape, corte: Rect, hallados: &mut Vec<(String, f32)>) {
        match forma {
            egui::Shape::Vec(v) => v.iter().for_each(|f| buscar(f, corte, hallados)),
            egui::Shape::Text(texto) if texto.galley.text().starts_with("Interfaz ") => {
                let r = texto.visual_bounding_rect();
                assert!(corte.contains(r.center()));
                hallados.push((texto.galley.text().to_string(), r.center().y));
            }
            _ => {}
        }
    }
    let mut hallados = Vec::new();
    for forma in t.cuadro(0.016).shapes {
        buscar(&forma.shape, forma.clip_rect, &mut hallados);
    }
    hallados
}

#[test]
fn muchos_aparatos_caben_y_se_alcanzan_con_la_rueda() {
    for (w, h) in TAMANOS_GABINETE {
        let (w, h) = (w as f32, h as f32);
        let mut t = con_aparatos(w, h, 14, 11);
        let vistos = renglones_de_audio(&mut t);
        assert!(vistos.iter().all(|(_, y)| *y < h - 8.0), "{w}x{h} {vistos:?}");
        assert!(vistos.iter().any(|(n, _)| n == "Interfaz 14 entrada"), "{w}x{h} {vistos:?}");
        assert!(vistos.iter().any(|(n, _)| n == "Interfaz 1 salida"), "{w}x{h} {vistos:?}");
        let y = vistos.iter().find(|(n, _)| n == "Interfaz 1 salida").unwrap().1;
        t.eventos.push(Event::PointerMoved(Pos2::new(w * 0.85, y)));
        t.cuadro(0.016);
        for _ in 0..40 {
            t.eventos.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, -30.0), modifiers: Modifiers::NONE });
            t.cuadro(0.016);
        }
        let vistos = renglones_de_audio(&mut t);
        assert!(vistos.iter().any(|(n, _)| n == "Interfaz 11 salida"), "{w}x{h} {vistos:?}");
        assert!(vistos.iter().any(|(n, _)| n == "Interfaz 14 entrada"), "{w}x{h} {vistos:?}");
    }
}

#[test]
fn pocos_aparatos_salen_completos() {
    for (w, h) in TAMANOS_GABINETE {
        assert_eq!(renglones_de_audio(&mut con_aparatos(w as f32, h as f32, 3, 2)).len(), 5, "{w}x{h}");
    }
}

#[test]
#[ignore]
fn retratos_de_aparatos() {
    for (w, h) in [(1_100.0, 700.0), (640.0, 440.0)] {
        con_aparatos(w, h, 14, 11).retratar(&format!("/tmp/anim/aparatos-{w}.png"));
        con_aparatos(w, h, 3, 2).retratar(&format!("/tmp/anim/pocos-{w}.png"));
    }
}
