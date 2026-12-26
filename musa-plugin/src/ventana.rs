use std::thread;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt, EventMask, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

const MINIMO: (i32, i32) = (840, 600);

fn buscar(con: &RustConnection, raiz: Window, titulo: &str) -> Option<Window> {
    let hijas = con.query_tree(raiz).ok()?.reply().ok()?.children;
    hijas.into_iter().find(|w| {
        con.get_property(false, *w, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|r| r.value == titulo.as_bytes())
    })
}

fn estirar(con: &RustConnection, madre: Window, ancho: u16, alto: u16) -> Option<()> {
    for hija in con.query_tree(madre).ok()?.reply().ok()?.children {
        let actual = con.get_geometry(hija).ok()?.reply().ok()?;
        if (actual.width, actual.height) != (ancho, alto) {
            let tamano = ConfigureWindowAux::new().width(u32::from(ancho)).height(u32::from(alto));
            con.configure_window(hija, &tamano).ok()?;
        }
    }
    con.flush().ok()
}

fn seguir(titulo: &str) -> Option<()> {
    let (con, pantalla) = x11rb::connect(None).ok()?;
    let raiz = con.setup().roots[pantalla].root;
    let madre = (0..200).find_map(|_| {
        thread::sleep(Duration::from_millis(50));
        buscar(&con, raiz, titulo).filter(|w| {
            con.query_tree(*w).ok().and_then(|c| c.reply().ok()).is_some_and(|r| !r.children.is_empty())
        })
    })?;
    let mut limites = WmSizeHints::new();
    limites.min_size = Some(MINIMO);
    limites.set_normal_hints(&con, madre).ok()?;
    con.change_window_attributes(madre, &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY)).ok()?;
    let inicial = con.get_geometry(madre).ok()?.reply().ok()?;
    estirar(&con, madre, inicial.width, inicial.height)?;
    loop {
        match con.wait_for_event().ok()? {
            Event::ConfigureNotify(e) if e.window == madre => estirar(&con, madre, e.width, e.height)?,
            Event::DestroyNotify(e) if e.window == madre => return Some(()),
            _ => {}
        }
    }
}

pub fn seguir_tamano(titulo: &'static str) {
    thread::spawn(move || seguir(titulo));
}
