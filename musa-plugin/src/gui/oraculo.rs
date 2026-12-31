use copypasta::{ClipboardContext, ClipboardProvider};
use ia_flujo::chat::{detectar, modelos_con_clave, Conexion, IaLocal};
use nih_plug_egui::egui::{FontId, Key, Margin, RichText, TextEdit};

use super::escena::pastilla;
use super::lienzo::*;
use super::*;
use crate::oraculo::{modelo_corto, pedir, probar, AjustesOraculo, Fuente, Tarea, SERVICIOS};

const PETICION_MAXIMA: usize = 200;
const SUGERENCIAS: usize = 3;
const LARGO_CAMPO: usize = 400;

type Sonido = Result<(Preset, f32), String>;

#[derive(Default)]
pub struct Oraculo {
    pub ajustes: AjustesOraculo,
    pub locales: Option<Vec<IaLocal>>,
    pub peticion: String,
    pub pensando: Option<Tarea<Sonido>>,
    pub desde: Option<Instant>,
    pub en_ajustes: bool,
    buscando: Option<Tarea<Vec<IaLocal>>>,
    probando: Option<Tarea<Result<u64, String>>>,
    resultado: Option<String>,
    modelos: Vec<String>,
    pub corrido: f32,
    listados: Option<(String, String)>,
    listando: Option<Tarea<Result<Vec<String>, String>>>,
}

impl Oraculo {
    pub fn buscar(&mut self) {
        if self.buscando.is_none() {
            self.buscando = Some(Tarea::lanzar(detectar));
        }
    }

    fn locales(&self) -> &[IaLocal] {
        self.locales.as_deref().unwrap_or_default()
    }

    fn conexion(&self) -> Option<Conexion> {
        self.ajustes.conexion(self.locales())
    }

    fn local_en_uso(&self) -> Option<&IaLocal> {
        if self.ajustes.fuente == Fuente::Clave {
            return None;
        }
        let url = self.conexion()?.url;
        self.locales().iter().find(|ia| ia.url == url)
    }

    pub fn atender(&mut self) {
        if let Some(locales) = Tarea::recibir(&mut self.buscando) {
            self.locales = Some(locales);
        }
        if let Some(r) = Tarea::recibir(&mut self.probando) {
            self.resultado = Some(r.map_or_else(|e| e, |s| tr("Lista, {n} s").replace("{n}", &s.to_string())));
        }
        if let Some(r) = Tarea::recibir(&mut self.listando) {
            match r {
                Ok(modelos) => self.modelos = modelos,
                Err(error) => self.resultado = Some(error),
            }
        }
    }

    fn cuidar_clave(&mut self, url_anterior: &str) {
        if self.ajustes.url != url_anterior {
            self.ajustes.clave.clear();
            self.ajustes.modelo.clear();
            self.modelos.clear();
            self.listados = None;
        }
    }

    #[cfg(test)]
    pub fn con_modelos(&mut self, modelos: Vec<String>) {
        self.locales = Some(Vec::new());
        self.ajustes = AjustesOraculo { fuente: Fuente::Clave, ..Default::default() };
        self.modelos = modelos;
    }

    fn listar_modelos(&mut self) {
        let (url, clave) = (self.ajustes.direccion().to_string(), self.ajustes.clave.trim().to_string());
        let datos = (url.clone(), clave.clone());
        if url.is_empty() || clave.is_empty() || self.listando.is_some() || self.listados.as_ref() == Some(&datos) {
            return;
        }
        self.listados = Some(datos);
        self.modelos.clear();
        self.listando = Some(Tarea::lanzar(move || modelos_con_clave(&url, &clave).map_err(|e| e.to_string())));
    }
}

fn guardar_ajustes(gui: &mut EstadoGui) {
    gui.oraculo.resultado = None;
    if let Err(error) = gui.oraculo.ajustes.guardar() {
        gui.avisar(format!("No se pudo guardar: {error}"));
    }
}

pub fn recibir_sonido(gui: &mut EstadoGui, params: &MusaParams, estado: &Estado, setter: &ParamSetter) {
    if gui.oraculo.pensando.is_none() {
        return;
    }
    let respuesta = match Tarea::recibir(&mut gui.oraculo.pensando) {
        Some(respuesta) => respuesta,
        None if gui.oraculo.pensando.is_some() => return,
        None => Err("El Oráculo no respondió".into()),
    };
    gui.oraculo.desde = None;
    let indice = respuesta.and_then(|(preset, nivel)| agregar_sonido(gui, params, estado, &dir_presets(), preset, nivel));
    match indice {
        Ok(indice) => {
            fijar_preset(params, setter, indice as i32);
            gui.oraculo.peticion.clear();
            if gui.panel == Panel::Nuevo {
                gui.panel = Panel::Pedal;
            }
        }
        Err(error) => gui.avisar(error),
    }
}

pub fn agregar_sonido(gui: &mut EstadoGui, params: &MusaParams, estado: &Estado, dir: &Path, preset: Preset, nivel: f32) -> Result<usize, String> {
    let existentes = params.presets.read().map(|p| p.clone()).unwrap_or_default();
    let (carpeta, preset) = crate::nuevo::agregar(dir, preset, &existentes)?;
    gui.rutas.insert(preset.id.clone(), carpeta.join("icono.png"));
    let indice = match (params.presets.write(), params.compensaciones.write()) {
        (Ok(mut lista), Ok(mut niveles)) => {
            let indice = lista.len();
            lista.push(preset);
            niveles.resize(indice, 0.0);
            niveles.push(nivel);
            indice
        }
        _ => return Err("No se pudo agregar el preset".into()),
    };
    estado.ediciones.fetch_add(1, Ordering::Release);
    gui.traer_iconos();
    Ok(indice)
}

fn boton(l: &mut Lienzo, e: &mut Escena, clave: &'static str, texto: &str, (x, y, w): (f32, f32, f32), vivo: bool) -> bool {
    let r = l.zona(clave, x, y, w, 36.0, if vivo { Sense::click() } else { Sense::hover() });
    let y=y+e.suaves.presion(&r);
    let sobre = e.suaves.hacia(clave, 0, if vivo && r.hovered() { 1.0 } else { 0.0 }, 0.075);
    let puesto = e.suaves.hacia(clave, 1, if vivo { 1.0 } else { 0.0 }, 0.12);
    l.caja(x, y, w, 36.0, mezclar(LINO, mezclar(GRANATE, Color32::from_rgb(0x96, 0x42, 0x4c), sobre), puesto));
    l.texto(texto, x + w / 2.0, y + 18.0, 15.0, Letra::Firme, mezclar(SEPIA, CREMA, puesto), Align2::CENTER_CENTER);
    vivo && r.clicked()
}

fn palabra(l: &mut Lienzo, clave: &'static str, texto: &str, (x, y): (f32, f32)) -> bool {
    let r = l.zona(clave, x, y, 60.0, 34.0, Sense::click());
    l.texto(texto, x + 30.0, y + 17.0, 14.0, Letra::Firme, if r.hovered() || r.has_focus() { TINTA } else { GRANATE }, Align2::CENTER_CENTER);
    r.clicked()
}

fn campo(l: &mut Lienzo, clave: &'static str, (x, y, w): (f32, f32, f32), texto: &mut String, pista: &str, secreto: bool) -> egui::Response {
    l.caja(x, y, w, 34.0, ARENA);
    if l.inactivo {
        return l.zona(clave, x, y, w, 34.0, Sense::hover());
    }
    let edicion = TextEdit::singleline(texto)
        .id(egui::Id::new(clave))
        .font(FontId::proportional(15.0 * l.z))
        .text_color(l.tinta(TINTA))
        .hint_text(RichText::new(pista).color(l.tinta(SEPIA)))
        .frame(false)
        .margin(Margin::ZERO)
        .password(secreto)
        .char_limit(LARGO_CAMPO);
    l.ui.put(l.marco(x + 11.0, y + 7.0, w - 22.0, 20.0), edicion)
}

pub fn panel_nuevo(l: &mut Lienzo, p: (f32, f32, f32), e: &mut Escena, gui: &mut EstadoGui) -> bool {
    let (x, y, w) = p;
    l.texto(tr("Preset nuevo"), x, y + 24.0, 28.0, Letra::Titulo, TINTA, Align2::LEFT_CENTER);
    let a_mano = boton(l, e, "a_mano", tr("Armarlo a mano"), (x, y + 58.0, w), true);
    l.texto(tr("Oráculo"), x, y + 134.0, 24.0, Letra::Titulo, TINTA, Align2::LEFT_CENTER);
    let (cy, alto) = (y + 158.0, 92.0);
    l.caja(x, cy, w, alto, ARENA);
    let pensando = gui.oraculo.pensando.is_some();
    let mut entrar = false;
    if pensando || l.inactivo {
        let galera = l.parrafo(&gui.oraculo.peticion, w - 22.0, 15.0, SEPIA);
        l.recortar(x, cy, w, alto);
        l.galera(galera, x + 11.0, cy + 10.0);
        l.soltar();
    } else {
        let edicion = TextEdit::multiline(&mut gui.oraculo.peticion)
            .id(egui::Id::new("peticion"))
            .font(FontId::proportional(15.0 * l.z))
            .text_color(l.tinta(TINTA))
            .hint_text(RichText::new(tr("Surf con mucho eco")).color(l.tinta(SEPIA)))
            .frame(false)
            .margin(Margin::ZERO)
            .return_key(None)
            .desired_rows(4)
            .char_limit(PETICION_MAXIMA);
        let r = l.ui.put(l.marco(x + 11.0, cy + 10.0, w - 22.0, alto - 20.0), edicion);
        entrar = r.has_focus() && l.ui.input(|i| i.key_pressed(Key::Enter));
    }
    let by = cy + alto + 10.0;
    let conexion = gui.oraculo.conexion();
    if pensando {
        if boton(l, e, "cancelar", tr("Cancelar"), (x, by, w), true) {
            gui.oraculo.pensando = None;
            gui.oraculo.desde = None;
        }
    } else {
        let listo = conexion.is_some() && !gui.oraculo.peticion.trim().is_empty();
        if boton(l, e, "pedir", tr("Pedir"), (x, by, w), listo) || (entrar && listo) {
            if let Some(conexion) = conexion.clone() {
                let peticion = gui.oraculo.peticion.trim().to_string();
                gui.oraculo.desde = Some(Instant::now());
                gui.oraculo.pensando = Some(Tarea::lanzar(move || pedir(&conexion, &peticion)));
            }
        }
    }
    let sy = by + 56.0;
    let texto = match (&gui.oraculo.desde, &conexion) {
        (Some(desde), _) => tr("Pensando… {n} s").replace("{n}", &desde.elapsed().as_secs().to_string()),
        (None, Some(c)) => modelo_corto(&c.modelo),
        (None, None) if gui.oraculo.locales.is_none() => tr("Buscando IA…").into(),
        (None, None) => tr("Sin IA. Configúrala aquí").into(),
    };
    let (texto, tam) = l.ajustado(&texto, w, 14.0, 11.0, Letra::Texto);
    let r = l.zona("ia_en_uso", x, sy - 12.0, w, 24.0, if pensando { Sense::hover() } else { Sense::click() });
    l.texto(&texto, x + w / 2.0, sy, tam, Letra::Texto, if r.hovered() && !pensando { GRANATE } else { SEPIA }, Align2::CENTER_CENTER);
    if r.clicked() {
        gui.oraculo.en_ajustes = true;
        gui.panel = Panel::Ajustes;
    }
    a_mano
}

fn renglon(l: &mut Lienzo, i: usize, (x, y, w): (f32, f32, f32), texto: &str, puesto: bool) -> bool {
    let r = l.zona(("ia", i), x, y - 16.0, w, 32.0, Sense::click());
    if puesto || r.hovered() {
        l.caja(x, y - 16.0, w, 32.0, if puesto { GRANATE } else { ARENA });
    }
    let (texto, tam) = l.ajustado(texto, w - 24.0, 15.0, 12.0, Letra::Texto);
    l.texto(&texto, x + 12.0, y, tam, Letra::Texto, if puesto { CREMA } else { TINTA }, Align2::LEFT_CENTER);
    r.clicked()
}

pub fn panel_ia(l: &mut Lienzo, (x, y, w): (f32, f32, f32), e: &mut Escena, gui: &mut EstadoGui) {
    let mut y = y;
    let mut cambio = false;
    let locales = gui.oraculo.locales().to_vec();
    let en_uso = gui.oraculo.local_en_uso().map(|ia| ia.nombre);
    if locales.is_empty() {
        let texto = if gui.oraculo.locales.is_none() { tr("Buscando IA local…") } else { tr("No hay IA local") };
        l.texto(texto, x, y, 15.0, Letra::Texto, SEPIA, Align2::LEFT_CENTER);
        y += 34.0;
    }
    for (i, ia) in locales.iter().enumerate() {
        let puesto = en_uso == Some(ia.nombre);
        if renglon(l, i, (x, y, w), ia.nombre, puesto) && !puesto {
            gui.oraculo.ajustes.fuente = Fuente::Local { programa: ia.nombre.into(), modelo: ia.modelos[0].clone() };
            cambio = true;
        }
        y += 34.0;
    }
    let con_clave = en_uso.is_none() && gui.oraculo.locales.is_some() && !matches!(gui.oraculo.ajustes.fuente, Fuente::Local { .. });
    if renglon(l, locales.len(), (x, y, w), tr("Con API key"), con_clave) && !con_clave {
        gui.oraculo.ajustes.fuente = Fuente::Clave;
        cambio = true;
    }
    y += 30.0;
    let mut sugeridos = Vec::new();
    if let Some(ia) = locales.iter().find(|ia| Some(ia.nombre) == en_uso) {
        let cortos: Vec<String> = ia.modelos.iter().map(|m| modelo_corto(m)).collect();
        let opciones: Vec<&str> = cortos.iter().map(String::as_str).collect();
        let actual = gui.oraculo.conexion().and_then(|c| ia.modelos.iter().position(|m| *m == c.modelo)).unwrap_or(0);
        if opciones.len() > 1 {
            if let Some(nuevo) = pastilla(l, e, usize::MAX, (x + w / 2.0, y + 19.0), w, &opciones, actual as f32) {
                gui.oraculo.ajustes.fuente = Fuente::Local { programa: ia.nombre.into(), modelo: ia.modelos[nuevo as usize].clone() };
                cambio = true;
            }
        } else {
            l.texto(opciones[0], x + 12.0, y + 12.0, 14.0, Letra::Texto, SEPIA, Align2::LEFT_CENTER);
        }
        y += 48.0;
    } else if con_clave {
        let servicios = SERVICIOS.map(|(n, _)| n);
        let actual = gui.oraculo.ajustes.indice_servicio();
        if let Some(nuevo) = pastilla(l, e, usize::MAX - 1, (x + w / 2.0, y + 19.0), w, &servicios.map(tr), actual as f32) {
            let ajustes = &mut gui.oraculo.ajustes;
            ajustes.servicio = servicios[nuevo as usize].into();
            ajustes.clave.clear();
            ajustes.modelo.clear();
            gui.oraculo.modelos.clear();
            gui.oraculo.listados = None;
            cambio = true;
        }
        y += 46.0;
        if SERVICIOS[actual].1.is_empty() {
            let antes = gui.oraculo.ajustes.url.clone();
            cambio |= campo(l, "ia_url", (x, y, w), &mut gui.oraculo.ajustes.url, "https://…/v1", false).lost_focus();
            gui.oraculo.cuidar_clave(&antes);
            y += 40.0;
        }
        l.caja(x, y, w, 34.0, ARENA);
        cambio |= campo(l, "ia_clave", (x, y, w - 122.0), &mut gui.oraculo.ajustes.clave, "API key", true).lost_focus();
        if palabra(l, "ia_pegar", tr("Pegar"), (x + w - 60.0, y)) {
            match ClipboardContext::new().and_then(|mut p| p.get_contents()) {
                Ok(texto) if !texto.trim().is_empty() => {
                    gui.oraculo.ajustes.clave = texto.trim().chars().take(LARGO_CAMPO).collect();
                    cambio = true;
                }
                Ok(_) => gui.avisar("No hay texto para pegar"),
                Err(_) => gui.avisar("No pude leer el portapapeles"),
            }
        }
        if !gui.oraculo.ajustes.clave.is_empty() && palabra(l, "ia_copiar", tr("Copiar"), (x + w - 122.0, y)) {
            l.ui.ctx().copy_text(gui.oraculo.ajustes.clave.clone());
        }
        gui.oraculo.ajustes.clave.retain(|c| !c.is_whitespace());
        y += 40.0;
        let pista = match gui.oraculo.modelos.len() {
            0 => tr("Modelo").to_string(),
            n => tr("Busca entre {n} modelos").replace("{n}", &n.to_string()),
        };
        let r = campo(l, "ia_modelo", (x, y, w), &mut gui.oraculo.ajustes.modelo, &pista, false);
        cambio |= r.lost_focus();
        if r.changed() {
            gui.oraculo.corrido = 0.0;
        }
        y += 40.0;
        if !l.inactivo && !l.ui.memory(|m| m.has_focus(egui::Id::new("ia_clave")) || m.has_focus(egui::Id::new("ia_url"))) {
            gui.oraculo.listar_modelos();
        }
        let buscado = gui.oraculo.ajustes.modelo.trim().to_lowercase();
        if !gui.oraculo.modelos.contains(&gui.oraculo.ajustes.modelo) {
            sugeridos = gui.oraculo.modelos.iter().filter(|m| m.to_lowercase().contains(&buscado)).cloned().collect();
        }
    }
    let sobran = sugeridos.len().saturating_sub(SUGERENCIAS) as f32;
    let alto = 30.0 * SUGERENCIAS as f32;
    if sobran > 0.0 {
        if !l.inactivo && l.ui.rect_contains_pointer(l.marco(x, y - 4.0, w, alto)) {
            gui.oraculo.corrido -= l.ui.input(|i| i.raw_scroll_delta.y) / 30.0;
        }
        let largo = (alto * SUGERENCIAS as f32 / sugeridos.len() as f32).max(14.0);
        let avance = (gui.oraculo.corrido / sobran).clamp(0.0, 1.0);
        l.caja(x + w + 4.0, y - 4.0 + (alto - largo) * avance, 3.0, largo, GRANATE);
    }
    gui.oraculo.corrido = gui.oraculo.corrido.clamp(0.0, sobran);
    let primero = gui.oraculo.corrido.round() as usize;
    for (i, modelo) in sugeridos.iter().skip(primero).take(SUGERENCIAS).enumerate() {
        if renglon(l, 10 + i, (x, y + 12.0, w), modelo, false) {
            gui.oraculo.ajustes.modelo.clone_from(modelo);
            cambio = true;
        }
        y += 30.0;
    }
    if sugeridos.is_empty() {
        let conexion = gui.oraculo.conexion();
        let probando = gui.oraculo.probando.is_some();
        if boton(l, e, "probar", tr("Probar"), (x, y + 4.0, 92.0), conexion.is_some() && !probando) {
            gui.oraculo.resultado = None;
            gui.oraculo.probando = conexion.map(|c| Tarea::lanzar(move || probar(&c)));
        }
        let texto = traducir(if probando { "Probando…" } else { gui.oraculo.resultado.as_deref().unwrap_or_default() });
        let (texto, tam) = l.ajustado(&texto, w - 104.0, 14.0, 11.0, Letra::Texto);
        l.texto(&texto, x + 104.0, y + 22.0, tam, Letra::Texto, SEPIA, Align2::LEFT_CENTER);
    }
    if cambio {
        guardar_ajustes(gui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cambiar_de_direccion_olvida_la_clave() {
        let mut oraculo = Oraculo::default();
        oraculo.ajustes.url = "https://uno.test/v1".into();
        oraculo.ajustes.clave = "secreta".into();
        oraculo.cuidar_clave("https://uno.test/v1");
        assert_eq!(oraculo.ajustes.clave, "secreta");
        oraculo.ajustes.url = "https://otro.test/v1".into();
        oraculo.cuidar_clave("https://uno.test/v1");
        assert!(oraculo.ajustes.clave.is_empty());
    }
}
