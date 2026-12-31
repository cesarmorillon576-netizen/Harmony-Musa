use super::lienzo::*;
use super::*;
use egui::{Key, Modifiers};

pub(super) fn dibujo(l: &Lienzo, x: f32, y: f32, escala: f32, g: Gabinete, detalle: Color32) {
    let (n, pulgadas) = g.bocinas();
    if n == 0 {
        l.aro(x, y, 9.0 * escala, 1.7 * escala, detalle);
        l.linea(&[(x - 6.0 * escala, y + 6.0 * escala), (x + 6.0 * escala, y - 6.0 * escala)], 1.7 * escala, detalle);
        return;
    }
    let columnas = if n > 1 && g != Gabinete::Bajo { 2 } else { 1 };
    let filas = n / columnas;
    let radio = f32::from(pulgadas) * escala * if n == 1 { 0.57 } else { 0.41 };
    let paso = radio * 2.1;
    let ancho = columnas as f32 * paso + 6.0 * escala;
    let alto = filas as f32 * paso + 6.0 * escala;
    l.caja(x - ancho / 2.0, y - alto / 2.0, ancho, alto, BARRO);
    let fondo = match g {
        Gabinete::Abierto => CREMA,
        Gabinete::Moderno => GRANATE,
        _ => TINTA,
    };
    l.caja(x - ancho / 2.0 + escala, y - alto / 2.0 + escala, ancho - 2.0 * escala, alto - 2.0 * escala, fondo);
    if g == Gabinete::Moderno {
        l.caja(x - ancho / 2.0, y - alto / 2.0 - 2.5 * escala, ancho, 3.0 * escala, SEPIA);
        l.caja(x - 4.0 * escala, y - alto / 2.0 - escala, 8.0 * escala, escala, CREMA);
    }
    for i in 0..n {
        let cx = x + ((i % columnas) as f32 - (columnas - 1) as f32 / 2.0) * paso;
        let cy = y + ((i / columnas) as f32 - (filas - 1) as f32 / 2.0) * paso;
        l.disco(cx, cy, radio, if g.es_bajo() { LINO } else { BARRO });
        l.disco(cx, cy, radio * 0.43, TIERRA);
    }
}

pub(super) fn mostrar(base: &mut Lienzo, escena: &mut Escena, actual: Gabinete, avance: f32) -> (bool, Option<Gabinete>) {
    let ctx = base.ui.ctx().clone();
    let marco = base.ui.max_rect();
    let z = base.z;
    let fila = (32.0 / z).max(39.0);
    let ancho = 428.0;
    let alto = 40.0 + fila * 5.0 + 8.0;
    let pos = base.punto(escena.ancla);
    let abierto = escena.selector.is_some();
    let x = ((pos.x - marco.left()) / z).min(marco.width() / z - ancho - 4.0).max(0.0);
    let y = ((pos.y - marco.top()) / z + 4.0 * avance).min(marco.height() / z - alto - 4.0).max(0.0);
    let area =
        egui::Area::new("selector de gabinetes".into()).order(egui::Order::Foreground).fixed_pos(marco.min).fade_in(false).movable(false).constrain(false);
    let mut pintar = |ui: &mut Ui| {
        ui.set_min_size(marco.size());
        let mut l = Lienzo::nuevo(ui, z);
        l.material = base.material.clone();
        l.inactivo = !abierto;
        let fuera = l.zona("fondo", 0.0, 0.0, marco.width() / z, marco.height() / z, Sense::click());
        l.zona("papel", x, y, ancho, alto, Sense::click());
        l.ui.set_clip_rect(l.marco(x, y, ancho + 4.0, (alto + 4.0) * avance));
        l.recortar(x, y, ancho + 4.0, (alto + 4.0) * avance);
        l.caja(x + 3.0, y + 3.0, ancho, alto, SEPIA);
        l.caja(x, y, ancho, alto, LINO);
        l.caja(x + 1.0, y + 1.0, ancho - 2.0, alto - 2.0, MARFIL);
        texturas::papel(&l, l.marco(x + 1.0, y + 1.0, ancho - 2.0, alto - 2.0));
        l.caja(x, y, ancho, 2.0, GRANATE);
        let mut elegido = None;
        let columna = (ancho - 24.0) / 2.0;
        let grupos = [&Gabinete::GUITARRA[..], &Gabinete::BAJO[..]];
        let mut opcion = |l: &mut Lienzo, g: Gabinete, izq, arriba, w| {
            let zona = l.marco(izq, arriba, w, fila);
            let r = l.ui.interact(zona, l.ui.id().with(g.nombre()), if abierto { Sense::click() } else { Sense::hover() });
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            let seleccionado = g == actual;
            if seleccionado || r.hovered() {
                l.caja(izq, arriba, w, fila, if seleccionado { GRANATE } else { ARENA });
            }
            let centro = arriba + fila / 2.0 + escena.suaves.presion(&r);
            dibujo(l, izq + 22.0, centro, 1.0, g, if seleccionado { CREMA } else { SEPIA });
            let tinta = if seleccionado { CREMA } else { TINTA };
            l.texto(tr(g.nombre()), izq + 44.0, centro, (12.0 / z).max(16.0), Letra::Texto, tinta, Align2::LEFT_CENTER);
            let (n, pulgadas) = g.bocinas();
            if n > 0 {
                l.texto(&format!("{n}x{pulgadas}"), izq + w - 9.0, centro, (11.0 / z).max(14.0), Letra::Texto, tinta, Align2::RIGHT_CENTER);
            }
            r.clicked() && !seleccionado
        };
        for (c, grupo) in grupos.iter().enumerate() {
            let izq = x + 8.0 + c as f32 * (columna + 8.0);
            l.texto([tr("Guitarra"), tr("Bajo")][c], izq + 8.0, y + 21.0, 20.0, Letra::Titulo, GRANATE, Align2::LEFT_CENTER);
            for (i, &g) in grupo.iter().enumerate() {
                if opcion(&mut l, g, izq, y + 40.0 + i as f32 * fila, columna) {
                    elegido = Some(g);
                }
            }
        }
        let pie = y + 40.0 + fila * 4.0;
        let derecha = x + 16.0 + columna;
        l.caja(derecha, pie - 4.0, columna, 1.0, LINO);
        if opcion(&mut l, Gabinete::Apagado, derecha, pie, columna) {
            elegido = Some(Gabinete::Apagado);
        }
        if !abierto {
            return (false, None);
        }
        if escena.teclado {
            l.foco();
        }
        let opciones: Vec<_> = Gabinete::GUITARRA.into_iter().chain(Gabinete::BAJO).chain([Gabinete::Apagado]).collect();
        let i = opciones.iter().position(|g| *g == actual).unwrap();
        for (tecla, destino) in [
            (
                Key::ArrowDown,
                match i {
                    4 | 7 => 8,
                    8 => 0,
                    _ => i + 1,
                },
            ),
            (
                Key::ArrowUp,
                match i {
                    0 | 5 => 8,
                    8 => 7,
                    _ => i - 1,
                },
            ),
            (
                Key::ArrowRight,
                if i == 4 {
                    8
                } else if i < 5 {
                    5 + i.min(2)
                } else {
                    i
                },
            ),
            (
                Key::ArrowLeft,
                if i == 8 {
                    4
                } else if (5..8).contains(&i) {
                    i - 5
                } else {
                    i
                },
            ),
        ] {
            if ctx.input_mut(|entrada| entrada.consume_key(Modifiers::NONE, tecla)) && destino != i {
                elegido = Some(opciones[destino]);
            }
        }
        (fuera.clicked(), elegido)
    };
    if abierto {
        ctx.memory_mut(|m| m.set_modal_layer(area.layer()));
        area.show(&ctx, pintar).inner
    } else {
        let mut salida = base.ui.new_child(egui::UiBuilder::new().id_salt("cierre").max_rect(marco));
        pintar(&mut salida)
    }
}
