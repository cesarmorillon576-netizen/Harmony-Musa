#[cfg(target_os = "linux")]
mod sistema {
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
}

#[cfg(windows)]
mod sistema {
    use std::ptr::{null, null_mut};
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetClientRect, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindow, LoadIconW, SendMessageW, SetWindowPos, SystemParametersInfoW,
        GW_CHILD, ICON_BIG, ICON_SMALL, SPI_GETWORKAREA, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER, WM_SETICON,
    };

    const MARCO: (f64, f64) = (20.0, 50.0);

    fn medida(ventana: HWND) -> (i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetClientRect(ventana, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    fn buscar(titulo: &[u16]) -> Option<HWND> {
        let mut ventana = null_mut();
        loop {
            ventana = unsafe { FindWindowExW(null_mut(), ventana, null(), titulo.as_ptr()) };
            if ventana.is_null() {
                return None;
            }
            let mut proceso = 0;
            unsafe { GetWindowThreadProcessId(ventana, &mut proceso) };
            if proceso == unsafe { GetCurrentProcessId() } {
                return Some(ventana);
            }
        }
    }

    fn poner_icono(ventana: HWND) {
        unsafe {
            let icono = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
            for tamano in [ICON_SMALL, ICON_BIG] {
                SendMessageW(ventana, WM_SETICON, tamano as usize, icono as isize);
            }
        }
    }

    pub fn seguir_tamano(titulo: &'static str) {
        let titulo: Vec<u16> = titulo.encode_utf16().chain([0]).collect();
        thread::spawn(move || {
            let pausa = Duration::from_millis(30);
            let madre = (0..600).find_map(|_| {
                thread::sleep(pausa);
                buscar(&titulo).map(|v| v as isize)
            });
            let Some(madre) = madre.map(|v| v as HWND) else { return };
            poner_icono(madre);
            while unsafe { IsWindow(madre) } != 0 {
                let hija = unsafe { GetWindow(madre, GW_CHILD) };
                let (ancho, alto) = medida(madre);
                if !hija.is_null() && unsafe { IsIconic(madre) } == 0 && medida(hija) != (ancho, alto) {
                    unsafe { SetWindowPos(hija, null_mut(), 0, 0, ancho, alto, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
                }
                thread::sleep(pausa);
            }
        });
    }

    pub fn escala(ancho: u32, alto: u32) -> f64 {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let dpi = unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE);
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0);
            GetDpiForSystem()
        };
        let cabe = ((f64::from(r.right - r.left) - MARCO.0) / f64::from(ancho)).min((f64::from(r.bottom - r.top) - MARCO.1) / f64::from(alto));
        (f64::from(dpi.max(96)) / 96.0).min(cabe.max(0.6))
    }
}

#[cfg(target_os = "macos")]
mod sistema {
    pub fn seguir_tamano(_titulo: &'static str) {}
}

pub use sistema::seguir_tamano;

pub fn argumentos() -> Vec<String> {
    let mut lista: Vec<String> = std::env::args().collect();
    if crate::solo::con_motor() {
        lista.extend(["-b", "dummy"].map(String::from));
        #[cfg(windows)]
        lista.push(format!("--dpi-scale={:.3}", sistema::escala(crate::gui::ANCHO, crate::gui::ALTO_PLUGIN)));
    }
    lista
}
