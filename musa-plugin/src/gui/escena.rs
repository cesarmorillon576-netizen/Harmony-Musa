use std::collections::VecDeque;
use std::f32::consts::PI;

use nih_plug_egui::egui::Key;

use super::figuras::{dibujar, lira, pua, Gesto};
use super::lienzo::*;
use super::publico::{asientos, Publico};
use super::*;

const RENGLON_AUDIO: f32 = 34.0;
const NOMBRES: [&str; PEDALES] = [
    "Puerta", "Octavador", "Overdrive", "Compresor", "EQ", "Chorus", "Flanger", "Phaser", "Trémolo", "Doblador", "Delay", "Reverb",
];
const PERFIL_ALTURA: [f32; 11] = [0.0, 0.07, 0.16, 0.27, 0.38, 0.47, 0.57, 0.69, 0.8, 0.9, 1.0];
const PERFIL_RADIO: [f32; 11] = [0.47, 0.415, 0.47, 0.75, 0.95, 1.0, 0.965, 0.81, 0.625, 0.475, 0.41];
const RESPUESTA_S: f32 = 0.075;
const CONTROL_S: f32 = 0.12;
const ASIENTO_S: f32 = 0.034;
const CAIDA_S: f32 = 0.26;
const BARRIDO_S: f32 = 1.3;
const FILA: f32 = 36.0;
const SILENCIO_S: f32 = 4.0;
const COLA_S: f32 = 0.875;
const TOQUE_S: f32 = 0.02;
const SUELTA_S: f32 = 0.05;
const FILAS: usize = 7;
const ENTRE_FILAS_S: f32 = 0.012;
const GIRO_DESDE: f32 = PI * 0.75;
const GIRO: f32 = PI * 1.5;
const NOTA_VIVA: f32 = 0.12;
const PINCEL_S: f32 = 0.195;
const ALTO_OPCION: f32 = 36.0;
const PISO_SUBE_DB_S: f32 = 8.0;
const PISO_MAXIMO_DB: f32 = -14.0;

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Panel {
    #[default]
    Pedal,
    Afinador,
    Ajustes,
    Nuevo,
}

pub struct Escena {
    pub suaves: Suaves,
    pub t: f32,
    pub(super) selector: Option<(usize, String)>,
    pub(super) ancla: Punto,
    ultimo: Option<Instant>,
    ritmo: f32,
    desfase: f32,
    preset: Option<String>,
    portada: Option<usize>,
    pub(super) teclado: bool,
    cambio: f32,
    pub elegido: usize,
    panel_inicial: Option<usize>,
    panel_visible: Option<usize>,
    pub(super) publico: Publico,
    historia: VecDeque<(f32, f32)>,
    nivel: f32,
    toque: f32,
    callado: f32,
    piso_db: f32,
    gestos: [Gesto; PEDALES],
    fases: [f32; PEDALES],
    crudas: [f32; PEDALES],
    ritmos: [f32; PEDALES],
    recorrido: Option<f32>,
    ultima_rueda: f32,
    arrastre: f32,
    editando_nombre: bool,
    aparatos: [Option<f32>; 2],
}

impl Default for Escena {
    fn default() -> Self {
        Self {
            suaves: Suaves::default(),
            t: 0.0,
            selector: None,
            ancla: (0.0, 0.0),
            ultimo: None,
            ritmo: 0.0167,
            desfase: 0.0,
            preset: None,
            portada: None,
            teclado: false,
            cambio: -9.0,
            elegido: 2,
            panel_inicial: None,
            panel_visible: None,
            publico: Publico::default(),
            historia: VecDeque::new(),
            nivel: 0.0,
            toque: 0.0,
            callado: 0.0,
            piso_db: -66.0,
            gestos: [Gesto::default(); PEDALES],
            fases: [0.0; PEDALES],
            crudas: [0.0; PEDALES],
            ritmos: [0.0; PEDALES],
            recorrido: None,
            ultima_rueda: -9.0,
            arrastre: 0.0,
            editando_nombre: false,
            aparatos: [None; 2],
        }
    }
}

fn decibeles_a_unidad(nivel: f32, piso_db: f32) -> f32 {
    ((20.0 * nivel.max(1e-6).log10() - piso_db) / -piso_db).clamp(0.0, 1.0)
}

pub fn radio_vasija(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    let n = PERFIL_ALTURA.len();
    let i = (1..n - 1).take_while(|k| v > PERFIL_ALTURA[*k]).count();
    let pendiente = |k: usize| {
        if k == 0 || k == n - 1 || k == 5 {
            0.0
        } else {
            (PERFIL_RADIO[k + 1] - PERFIL_RADIO[k - 1]) / (PERFIL_ALTURA[k + 1] - PERFIL_ALTURA[k - 1])
        }
    };
    let h = PERFIL_ALTURA[i + 1] - PERFIL_ALTURA[i];
    let u = (v - PERFIL_ALTURA[i]) / h;
    let (a, b) = (u * u, u * u * u);
    (2.0 * b - 3.0 * a + 1.0) * PERFIL_RADIO[i]
        + (b - 2.0 * a + u) * h * pendiente(i)
        + (3.0 * a - 2.0 * b) * PERFIL_RADIO[i + 1]
        + (b - a) * h * pendiente(i + 1)
}

pub fn corto(texto: &str) -> String {
    let texto = texto.replace(" dB", "").replace(" %", "%");
    let (numero, unidad) = texto.split_once(' ').unwrap_or((&texto, ""));
    let mut numero = numero.replace(".0:1", ":1");
    if numero.contains('.') && !numero.contains(':') {
        numero = numero.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if numero == "+0" || numero == "-0" {
        numero = "0".into();
    }
    match unidad {
        "ms" | "Hz" => format!("{numero} {unidad}"),
        _ => numero,
    }
}

const INTERVALOS: [&str; 12] = [
    "Unísono", "2ª menor", "2ª mayor", "3ª menor", "3ª mayor", "Cuarta", "Tritono", "Quinta", "6ª menor", "6ª mayor", "7ª menor", "7ª mayor",
];
const CON_OCTAVA: [&str; 12] = ["Octava", "8ª+2ªm", "8ª+2ª", "8ª+3ªm", "8ª+3ª", "8ª+4ª", "8ª+trit.", "8ª+5ª", "8ª+6ªm", "8ª+6ª", "8ª+7ªm", "8ª+7ª"];

pub fn intervalo(semitonos: i32) -> &'static str {
    match semitonos.unsigned_abs() as usize {
        n @ 0..=11 => INTERVALOS[n],
        n @ 12..=23 => CON_OCTAVA[n - 12],
        _ => "2 octavas",
    }
}

fn pintar_intervalo(l: &Lienzo, semitonos: i32, (cx, cy): Punto, ancho: f32, color: Color32) {
    let flecha = if semitonos == 0 { 0.0 } else { 13.0 };
    let (texto, tam) = l.ajustado(tr(intervalo(semitonos)), ancho - flecha, 19.0, 11.0, Letra::Firme);
    l.texto(&texto, cx - flecha / 2.0, cy, tam, Letra::Firme, color, Align2::CENTER_CENTER);
    if semitonos != 0 {
        let (x, s) = (cx + l.ancho(&texto, tam, Letra::Firme) / 2.0 + 2.0, semitonos.signum() as f32);
        l.linea(&[(x, cy + 5.0 * s), (x, cy - 5.0 * s)], 1.8, color);
        l.linea(&[(x - 3.5, cy - 1.5 * s), (x, cy - 5.0 * s), (x + 3.5, cy - 1.5 * s)], 1.8, color);
    }
}

struct Plano {
    w: f32,
    h: f32,
    m: f32,
    x1: f32,
    banda_y: f32,
    banda_h: f32,
    y: f32,
    lista_w: f32,
    panel_x: f32,
    panel_w: f32,
    chico: bool,
}

impl Plano {
    fn nuevo(w: f32, h: f32) -> Self {
        let m = if w < 900.0 { 16.0 } else { 26.0 };
        let chico = h < 640.0;
        let (banda_y, banda_h) = (54.0, if chico { 92.0 } else { 120.0 });
        let x1 = w - m;
        let panel_w = (w * 0.29).max(248.0);
        Self {
            w,
            h,
            m,
            x1,
            banda_y,
            banda_h,
            y: banda_y + banda_h + if chico { 16.0 } else { 22.0 },
            lista_w: (w * 0.25).max(200.0),
            panel_x: x1 - panel_w,
            panel_w,
            chico,
        }
    }

    fn medidas(&self, escala: f32) -> texturas::Medidas {
        let alto = self.h - self.y - 40.0;
        let ancho = self.panel_x - self.m - self.lista_w - if self.w < 900.0 { 40.0 } else { 60.0 };
        texturas::Medidas {
            banda: (self.x1 - self.m, self.banda_h),
            cuerpo: (ancho.min(alto * 0.86), alto),
            dientes: if self.chico { 12.0 } else { 17.0 },
            escala,
        }
    }
}

pub fn escala(w: f32, h: f32) -> f32 {
    if w < 840.0 || h < 600.0 {
        (w / 840.0).min(h / 600.0).max(0.4)
    } else {
        (w / 1_100.0).min(h / 700.0).clamp(1.0, 2.4)
    }
}

impl Panel {
    fn indice(self, elegido: usize) -> usize {
        match self {
            Panel::Pedal => elegido,
            Panel::Afinador => PEDALES,
            Panel::Ajustes => PEDALES + 1,
            Panel::Nuevo => PEDALES + 2,
        }
    }
}

impl Escena {
    pub fn avanzar(&mut self, dt: f32) {
        self.t += dt;
        self.suaves.dt = dt;
    }

    fn reloj(&mut self) {
        let ahora = Instant::now();
        let dt = self.ultimo.map_or(0.016, |u| ahora.duration_since(u).as_secs_f32());
        self.ultimo = Some(ahora);
        self.ritmo += (dt.clamp(0.004, 0.05) - self.ritmo) * 0.08;
        self.desfase += dt.min(0.1) - self.ritmo;
        let correccion = (self.desfase * 0.1).clamp(-0.004, 0.004);
        self.desfase -= correccion;
        self.avanzar(self.ritmo + correccion);
    }

    #[cfg(test)]
    pub fn nivel(&self) -> f32 {
        self.nivel
    }

    fn aprender_piso(&mut self, db: f32, parejo: bool) {
        if db < self.piso_db {
            self.piso_db += (db - self.piso_db) * (1.0 - (-self.suaves.dt / 0.25).exp());
        } else if parejo {
            self.piso_db = (self.piso_db + PISO_SUBE_DB_S * self.suaves.dt).min(db).min(PISO_MAXIMO_DB);
        }
    }

    fn unidad(&self, amplitud: f32) -> f32 {
        let base = self.piso_db + 2.0;
        ((20.0 * amplitud.max(1e-4).log10() - base) / (-5.0 - base).max(9.0)).clamp(0.0, 1.0)
    }

    fn altura(&self, amplitud: f32) -> f32 {
        (1.15 * self.unidad(amplitud).powi(4)).min(1.0)
    }

    pub fn escuchar(&mut self, estado: &Estado) {
        let amplitud = estado.pulsos.nivel();
        self.aprender_piso(20.0 * amplitud.max(1e-4).log10(), estado.pulsos.parejo());
        self.nivel = self.unidad(amplitud);
        self.callado = if self.nivel > NOTA_VIVA { 0.0 } else { self.callado + self.suaves.dt };
        self.toque = self.altura(amplitud);
        self.historia.push_back((self.t, self.toque));
        while self.historia.front().is_some_and(|(t, _)| self.t - t > 5.0) {
            self.historia.pop_front();
        }
    }

    pub fn mirar_publico(&mut self, estado: &Estado, params: &MusaParams) {
        let ganancia = crate::dsp::db_a_ganancia(params.entrada.value());
        let fs = estado.frecuencia.load(Ordering::Relaxed);
        if fs > 0.0 {
            self.publico.escuchar(&estado.escucha, fs, ganancia, self.piso_db + 2.0, self.t, self.suaves.dt);
        }
    }

    pub(super) fn nivel_hace(&self, segundos: f32) -> f32 {
        let cuando = self.t - segundos;
        let i = self.historia.partition_point(|(t, _)| *t < cuando);
        match (i.checked_sub(1).and_then(|j| self.historia.get(j)), self.historia.get(i)) {
            (Some(&(a, anterior)), Some(&(b, siguiente))) => anterior + (siguiente - anterior) * ((cuando - a) / (b - a)),
            (Some(&(_, ultimo)), None) => ultimo,
            (None, Some(&(t, nivel))) if t == cuando => nivel,
            _ => 0.0,
        }
    }

    pub(super) fn gesto(&mut self, k: usize, viva: bool, estado: &Estado) -> Gesto {
        if !viva {
            return self.gestos[k];
        }
        let crudo = estado.pulsos.pedal(k);
        let presencia = curva((self.nivel - 0.035) * 3.0);
        let toque = self.toque;
        let dt = self.suaves.dt;
        let mut suave = |i: usize, meta: f32| {
            let previo = self.suaves.valor("gesto", k * 4 + i);
            self.suaves.desde("gesto", k * 4 + i, 0.0, meta, if meta > previo { TOQUE_S } else { SUELTA_S })
        };
        let mut g = Gesto {
            viva,
            ..Gesto::default()
        };
        let mut avance = dt * presencia;
        match ORDEN_CADENA[k] {
            PedalId::Puerta => g.pulso[0] = suave(0, crudo[0] * presencia),
            PedalId::Overdrive => g.pulso[0] = suave(0, crudo[0] * toque),
            PedalId::Compresor => g.pulso[0] = suave(0, (crudo[0] / 18.0).min(1.0) * toque),
            PedalId::Eq => {
                g.pulso = std::array::from_fn(|i| suave(i, decibeles_a_unidad(crudo[i], -34.0) * toque));
            }
            PedalId::Reverb => {
                let cola = decibeles_a_unidad(crudo[0], -54.0);
                let previo = self.suaves.valor("cola", 0);
                let sigue = self.suaves.hacia("cola", 0, toque, if toque > previo { TOQUE_S } else { COLA_S });
                let meta = sigue.min(cola);
                let previo = self.suaves.valor("reverb", k);
                g.pulso[0] = self.suaves.desde("reverb", k, 0.0, meta, if meta > previo { TOQUE_S } else { RESPUESTA_S });
                avance = dt * 0.55 * curva(g.pulso[0] * 4.0);
            }
            PedalId::Octavador => {
                g.pulso[0] = suave(0, toque);
                let vueltas = if crudo[1] > 20.0 { 0.5 + 0.4 * (crudo[1] / 40.0).log2().clamp(0.0, 5.0) } else { 0.0 };
                avance *= suave(1, vueltas);
            }
            PedalId::Delay => {
                let (tiempo, repite) = (crudo[1], crudo[2]);
                for (i, eco) in g.ecos.iter_mut().enumerate() {
                    let muestra = if i == 0 {
                        toque
                    } else {
                        let origen = self.nivel_hace(tiempo * i as f32);
                        let retorno = decibeles_a_unidad(crudo[0], self.piso_db);
                        origen.min(retorno) * repite.clamp(0.0, 1.0).powi(i as i32 - 1)
                    };
                    *eco = self.suaves.hacia("eco", i, muestra, TOQUE_S);
                }
            }
            PedalId::Doblador => {
                g.pulso[0] = suave(0, toque);
                g.pulso[1] = crudo[0] * presencia;
            }
            PedalId::Tremolo => g.pulso[0] = suave(0, presencia * (crudo[0] - 0.6)),
            PedalId::Chorus | PedalId::Flanger | PedalId::Phaser => {
                let real = crudo[0];
                let mezcla = 1.0 - (-dt / CAIDA_S).exp();
                let paso = (real - self.crudas[k]).rem_euclid(1.0);
                self.crudas[k] = real;
                if paso < 0.5 && dt > 0.0 {
                    self.ritmos[k] += (paso / dt - self.ritmos[k]) * mezcla;
                }
                let error = (real - self.fases[k] + 0.5).rem_euclid(1.0) - 0.5;
                avance = self.ritmos[k] * dt + error * mezcla;
                g.pulso[1] = suave(1, toque);
            }
        }
        let periodo = match ORDEN_CADENA[k] {
            PedalId::Overdrive => 2.0 * PI / 7.0,
            PedalId::Compresor => 2.0 * PI / 3.0,
            PedalId::Octavador => 2.0,
            _ => 1.0,
        };
        self.fases[k] = (self.fases[k] + avance).rem_euclid(periodo);
        match ORDEN_CADENA[k] {
            PedalId::Chorus | PedalId::Flanger | PedalId::Phaser => {
                g.pulso[0] = self.fases[k];
            }
            PedalId::Octavador => g.pulso[1] = (self.fases[k] * std::f32::consts::TAU) % (4.0 * PI),
            _ => {}
        }
        g.tiempo = self.fases[k];
        self.gestos[k] = g;
        g
    }

    fn notar_cambios(&mut self, activo: Option<&Preset>) {
        let id = activo.map(|p| p.id.as_str());
        if id != self.preset.as_deref() {
            if self.preset.is_some() {
                self.cambio = self.t;
            }
            self.preset = id.map(str::to_owned);
            self.editando_nombre = false;
        }
    }
}

pub fn conmutar(params: &MusaParams, estado: &Estado, gui: &mut EstadoGui, setter: &ParamSetter, indice: Option<usize>, id: PedalId, prendido: bool) {
    let param = params.modo(id);
    let Some(indice) = indice else {
        fijar_modo(param, setter, if prendido { Modo::Apagado } else { Modo::Encendido });
        return;
    };
    if let Ok(mut presets) = params.presets.write() {
        if let Some(preset) = presets.get_mut(indice) {
            let config = preset.pedales.entry(id).or_insert_with(|| PedalConfig {
                activo: false,
                valores: BTreeMap::new(),
            });
            config.activo = !prendido;
            gui.sin_guardar.insert(preset.id.clone(), preset.nombre.clone());
        }
    }
    fijar_modo(param, setter, Modo::SegunPreset);
    estado.ediciones.fetch_add(1, Ordering::Release);
    pedir_calibracion(params, gui, indice, Duration::from_millis(350));
}

pub fn vista(
    ui: &mut Ui,
    presets: &[Preset],
    vigente: Option<usize>,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
) {
    let mut escena = std::mem::take(&mut gui.escena);
    escena.reloj();
    escena.escuchar(estado);
    escena.mirar_publico(estado, params);
    pintar(ui, &mut escena, presets, vigente, gui, params, estado, setter);
    gui.escena = escena;
}

#[allow(clippy::too_many_arguments)]
pub fn pintar(
    ui: &mut Ui,
    escena: &mut Escena,
    presets: &[Preset],
    vigente: Option<usize>,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
) {
    let marco = ui.max_rect();
    let z = escala(marco.width(), marco.height());
    let plano = Plano::nuevo(marco.width() / z, marco.height() / z);
    let activo = vigente.and_then(|i| presets.get(i));
    if let Some((indice, id)) = &escena.selector {
        if Some(*indice) != vigente || activo.is_none_or(|p| p.id != *id) {
            escena.selector = None;
        } else {
            ui.input_mut(|i| {
                i.raw_scroll_delta = Vec2::ZERO;
                i.smooth_scroll_delta = Vec2::ZERO;
                if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                    escena.selector = None;
                }
            });
        }
    }
    ui.input(|i| {
        for ev in &i.events {
            match ev {
                egui::Event::Key { key: Key::Tab | Key::ArrowUp | Key::ArrowDown | Key::ArrowRight | Key::ArrowLeft, pressed: true, .. } => {
                    escena.teclado = true
                }
                egui::Event::PointerButton { .. } | egui::Event::PointerMoved(_) => escena.teclado = false,
                _ => (),
            }
        }
    });
    escena.notar_cambios(activo);
    let (cambiar, tinta) = escena.suaves.relevo("portada", escena.portada != vigente && escena.cambio >= 0.0);
    if cambiar || escena.cambio < 0.0 {
        escena.portada = vigente;
    }
    let mostrado = escena.portada.and_then(|i| presets.get(i));
    let prendidos = crate::presets::encendidos(activo, params.modos());
    let mut l = Lienzo::nuevo(ui, z);
    l.material = gui.texturas.pedir(l.ui.ctx(), plano.medidas(z * l.ui.ctx().pixels_per_point()));
    if l.material.is_some() {
        texturas::papel(&l, marco);
    } else {
        l.caja(0.0, 0.0, plano.w, plano.h, MARFIL);
    }
    l.caja(0.0, 0.0, plano.w, 5.0, GRANATE);
    let ayuda = cabecera(&mut l, &plano, escena, gui, params, estado, setter);
    banda(&mut l, &plano, escena, gui, params, estado, setter, vigente, mostrado, activo, tinta);
    lista(&mut l, &plano, escena, gui, params, setter, presets, vigente);
    anfora(&mut l, &plano, escena, gui, params, estado, setter, vigente, prendidos);
    let destino = gui.panel.indice(escena.elegido);
    let i = *escena.panel_visible.get_or_insert(destino);
    let (cambiar, visible) = escena.suaves.relevo("panel_visible", i != destino);
    if cambiar {
        escena.panel_visible = Some(destino);
    }
    let i = escena.panel_visible.unwrap();
    l.opacidad = if i < PEDALES { visible.min(tinta) } else { visible };
    l.inactivo = i != destino || (i < PEDALES && escena.portada != vigente);
    if l.opacidad > 0.001 {
        if i == PEDALES {
            panel_afinador(&mut l, &plano, escena, gui, estado);
        } else if i == PEDALES + 1 {
            panel_ajustes(&mut l, &plano, escena, gui);
        } else if i == PEDALES + 2 {
            if oraculo::panel_nuevo(&mut l, (plano.panel_x, plano.y, plano.panel_w), escena, gui) && crear_preset(gui, params, estado, setter, presets) {
                escena.editando_nombre = true;
                gui.panel = Panel::Pedal;
                escena.elegido = 0;
            }
        } else {
            panel_pedal(&mut l, &plano, escena, gui, params, estado, setter, vigente, mostrado, prendidos, i);
        }
    }
    l.opacidad = 1.0;
    l.inactivo = false;
    aviso(&mut l, &plano, gui);
    if let Some((texto, x, alfa)) = ayuda {
        let ancho = l.ancho(texto, 13.0, Letra::Texto) + 18.0;
        let izq = (x - ancho / 2.0).min(plano.x1 - ancho);
        l.alfa = alfa;
        l.caja(izq, 53.0, ancho, 26.0, TINTA);
        l.texto(texto, izq + ancho / 2.0, 66.0, 13.0, Letra::Texto, CREMA, Align2::CENTER_CENTER);
        l.alfa = 1.0;
    }
    let abierto = escena.selector.is_some();
    if escena.teclado && !abierto {
        l.foco();
    }
    let avance = escena.suaves.desde("selector", 0, 0.0, abierto as u8 as f32, ASIENTO_S);
    if let (Some(indice), Some(preset)) = (vigente, activo) {
        if abierto || avance > 0.005 {
            let (cierra, elegido) = gabinetes::mostrar(&mut l, escena, preset.gabinete, avance);
            if cierra {
                escena.selector = None;
            } else if let Some(g) = elegido {
                elegir_gabinete(params, estado, gui, indice, g);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Boton {
    Ajustes,
    Recargar,
    Nuevo,
    Afinador,
}

impl Boton {
    fn nombre(self) -> &'static str {
        match self {
            Boton::Ajustes => tr("Configuración"),
            Boton::Recargar => tr("Recargar presets"),
            Boton::Nuevo => tr("Preset nuevo"),
            Boton::Afinador => tr("Afinador"),
        }
    }

    fn dibujar(self, l: &Lienzo, x: f32, y: f32, color: Color32) {
        match self {
            Boton::Ajustes => {
                l.aro(x, y, 5.6, 2.2, color);
                for i in 0..8 {
                    let (s, c) = (i as f32 * PI / 4.0).sin_cos();
                    l.linea(&[(x + c * 6.0, y + s * 6.0), (x + c * 9.2, y + s * 9.2)], 2.8, color);
                }
            }
            Boton::Recargar => {
                l.arco((x, y), (8.0, 8.0), -0.5, 4.6, 2.2, color);
                l.linea(&[(x + 2.0, y - 12.0), (x - 1.6, y - 8.0), (x + 2.6, y - 4.4)], 2.2, color);
            }
            Boton::Nuevo => {
                l.linea(&[(x - 8.0, y), (x + 8.0, y)], 2.3, color);
                l.linea(&[(x, y - 8.0), (x, y + 8.0)], 2.3, color);
            }
            Boton::Afinador => {
                l.linea(&[(x - 5.0, y - 10.0), (x - 5.0, y - 3.0)], 2.3, color);
                l.linea(&[(x + 5.0, y - 10.0), (x + 5.0, y - 3.0)], 2.3, color);
                l.arco((x, y - 3.0), (5.0, 5.0), 0.0, PI, 2.3, color);
                l.linea(&[(x, y + 2.0), (x, y + 10.0)], 2.3, color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cabecera(
    l: &mut Lienzo,
    p: &Plano,
    e: &mut Escena,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
) -> Option<(&'static str, f32, f32)> {
    lira(l, p.m + 14.0, 31.0, 34.0, GRANATE, e.nivel, e.t);
    let mut x = p.m + 40.0;
    for letra in ["M", "U", "S", "A"] {
        l.texto(letra, x, 33.0, 25.0, Letra::Titulo, TINTA, Align2::LEFT_CENTER);
        x += l.ancho(letra, 25.0, Letra::Titulo) + 5.0;
    }
    let mut ayuda = None;
    let mut derecha = p.x1;
    for (k, boton) in [Boton::Ajustes, Boton::Recargar, Boton::Nuevo, Boton::Afinador].into_iter().enumerate() {
        let cx = derecha - 18.0;
        let r = l.zona(("boton", k), cx - 18.0, 13.0, 36.0, 36.0, Sense::click());
        let presion = e.suaves.presion(&r);
        let sobre = e.suaves.hacia("boton", k, r.hovered() as u8 as f32, ASIENTO_S);
        let suyo = match boton {
            Boton::Ajustes => Some(Panel::Ajustes),
            Boton::Nuevo => Some(Panel::Nuevo),
            Boton::Afinador => Some(Panel::Afinador),
            Boton::Recargar => None,
        };
        let abierto = suyo == Some(gui.panel);
        let puesto = e.suaves.hacia("boton_puesto", k, if abierto { 1.0 } else { 0.0 }, CONTROL_S);
        l.disco(cx, 31.0, 17.0, mezclar(mezclar(MARFIL, ARENA_VIVA, sobre), GRANATE, puesto));
        boton.dibujar(l, cx, 31.0 + presion * 1.6, mezclar(TINTA, CREMA, puesto));
        if boton == Boton::Ajustes && gui.solo.as_ref().is_some_and(|s| s.informe.aviso.is_some()) {
            l.disco(cx + 9.0, 22.0, 4.0, GRANATE);
        }
        if sobre > 0.005 {
            ayuda = Some((boton.nombre(), cx, sobre));
        }
        if r.clicked() {
            match boton {
                Boton::Ajustes | Boton::Nuevo => {
                    gui.panel = if abierto { Panel::Pedal } else { suyo.unwrap_or_default() };
                    if !abierto {
                        gui.oraculo.buscar();
                    }
                }
                Boton::Afinador => {
                    gui.panel = if abierto { Panel::Pedal } else { Panel::Afinador };
                    gui.afinador = Lectura::default();
                }
                Boton::Recargar => gui.pedir_recarga(params, estado, setter),
            }
        }
        derecha -= 42.0;
    }
    let largo = if p.w < 900.0 { 80.0 } else { 130.0 };
    volumen(l, e, setter, &params.salida, 1, tr("Salida"), (SALIDA_MINIMA_DB, SALIDA_MAXIMA_DB), derecha - 8.0, largo);
    volumen(l, e, setter, &params.entrada, 0, tr("Entrada"), (0.0, 40.0), derecha - 98.0 - largo, largo);
    ayuda
}

#[allow(clippy::too_many_arguments)]
fn volumen(l: &mut Lienzo, e: &mut Escena, setter: &ParamSetter, param: &FloatParam, k: usize, nombre: &str, (min, max): (f32, f32), derecha: f32, largo: f32) {
    let actual = param.value();
    let texto = match actual.round() {
        _ if min < 0.0 && actual <= min => tr("Mudo").into(),
        0.0 => "0 dB".into(),
        db => format!("{db:+.0} dB"),
    };
    l.texto(&texto, derecha, 27.0, 16.0, Letra::Firme, TINTA, Align2::RIGHT_CENTER);
    let izq = derecha - 66.0 - largo;
    let r = l.zona(("volumen", k), izq - 10.0, 9.0, largo + 20.0, 42.0, Sense::click_and_drag());
    if r.double_clicked() {
        fijar_volumen(param, setter, 0.0);
    } else if let Some(pos) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
        let u = ((pos.x - l.punto((izq, 0.0)).x) / (largo * l.z)).clamp(0.0, 1.0);
        fijar_volumen(param, setter, (min + u * (max - min)).round());
    } else if r.hovered() {
        let rueda = l.ui.input(|i| i.raw_scroll_delta.y);
        if rueda != 0.0 {
            fijar_volumen(param, setter, (actual + rueda.signum()).clamp(min, max));
        }
    }
    let sobre = e.suaves.hacia("volumen_sobre", k, if r.hovered() { 1.0 } else { 0.0 }, RESPUESTA_S);
    let u = e.suaves.hacia("volumen", k, (actual - min) / (max - min), RESPUESTA_S * 0.5);
    l.trazo(&[(izq, 27.0), (izq + largo, 27.0)], 4.0, LINO);
    l.trazo(&[(izq, 27.0), (izq + largo * u, 27.0)], 4.0, GRANATE);
    pua(l, izq + largo * u, 27.0, 8.5 + sobre, TINTA);
    l.texto(nombre, izq + largo / 2.0, 45.0, 12.0, Letra::Texto, Color32::from_rgb(0x4a, 0x35, 0x2b), Align2::CENTER_CENTER);
}

fn teatro(l: &mut Lienzo, p: &Plano, e: &mut Escena) {
    let (alto, y) = (p.banda_h * 1.05, p.banda_y + 5.0);
    let ancho = 1.8;
    let cx = p.x1 - alto * ancho - 14.0;
    if l.material.is_none() {
        let gradas = 8;
        for i in 0..gradas {
            let r = alto * (0.4 + 0.6 * i as f32 / (gradas - 1) as f32);
            l.arco((cx, y), (r * ancho, r * 0.86), 0.02, 3.121, 1.0, Color32::from_rgb(0x86, 0x41, 0x46));
        }
    }
    for fila in 0..FILAS {
        let r = alto * (0.4 + 0.6 * (fila as f32 + 0.5) / FILAS as f32);
        let bandas = e.publico.hace(e.t, fila as f32 * ENTRE_FILAS_S);
        for (angulo, banda) in asientos(fila) {
            let (s, c) = angulo.sin_cos();
            let brinco = bandas[banda];
            let color = mezclar(Color32::from_rgb(0x95, 0x50, 0x55), Color32::from_rgb(0xf3, 0xbd, 0x86), (brinco * 1.4).min(1.0));
            l.disco(cx + c * r * ancho, y + s * r * 0.86 - alto * 0.034 * brinco, alto * (0.0125 + 0.008 * brinco), color);
        }
    }
    if l.material.is_none() {
        let escenario: Vec<Punto> = (0..=24)
            .map(|i| {
                let (s, c) = (i as f32 / 24.0 * PI).sin_cos();
                (cx + c * alto * 0.29 * ancho, y + s * alto * 0.25)
            })
            .collect();
        l.convexo(&escenario, Color32::from_rgb(0x6a, 0x22, 0x2d));
    }
    let quieto = e.suaves.hacia("quieto", 0, if e.callado > SILENCIO_S { 1.0 } else { 0.0 }, if e.callado > SILENCIO_S { BARRIDO_S * 0.5 } else { CONTROL_S });
    if quieto > 0.01 {
        let tam = p.banda_h * 0.2;
        l.alfa = quieto;
        l.recortar(cx - tam, y + p.banda_h * 0.02, tam * 2.0, tam * 1.25 * quieto);
        lira(l, cx, y + p.banda_h * 0.13, tam, Color32::from_rgb(0xf3, 0xbd, 0x86), 0.0, 0.0);
        l.soltar();
        l.alfa = 1.0;
    }
}

fn humo(l: &mut Lienzo, p: &Plano, e: &mut Escena, pensando: bool) {
    let hay = e.suaves.desde("humo", 0, 0.0, pensando as u8 as f32, BARRIDO_S * 0.6);
    if hay < 0.005 {
        return;
    }
    let (cx, h) = (p.x1 - p.banda_h * 1.05 * 1.8 - 14.0, p.banda_h);
    for i in 0..14 {
        let k = i as f32;
        let vida = (e.t * (0.10 + 0.013 * (k * 1.7).sin()) + k / 14.0).fract();
        let vaiven = (e.t * 0.5 + k * 2.4).sin() * h * 0.16;
        let x = cx + (k * 2.399).sin() * h * (0.35 + 1.25 * vida) + vaiven;
        let y = p.banda_y + h * (1.02 - 1.0 * vida);
        l.alfa = hay * 0.34 * (PI * vida).sin();
        l.nube(x, y, h * (0.3 + 0.42 * vida), mezclar(CREMA, BARRO, 0.35 + 0.35 * (k * 1.3).sin()));
    }
    l.alfa = 1.0;
}

#[allow(clippy::too_many_arguments)]
fn banda(
    l: &mut Lienzo,
    p: &Plano,
    e: &mut Escena,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
    vigente: Option<usize>,
    mostrado: Option<&Preset>,
    activo: Option<&Preset>,
    tinta: f32,
) {
    let (y, h) = (p.banda_y, p.banda_h);
    let limite = p.x1 - h * 1.05 * 3.6 - 14.0;
    l.fluido = tinta < 0.999;
    let radio = h * 0.36;
    let (ix, iy) = (p.m + 18.0 + radio, y + h / 2.0);
    let nx = ix + radio + 22.0;
    let ancho = limite - nx - 16.0;
    let (ny, tam) = (y + h * 0.37, if p.chico { 33.0 } else { 44.0 });
    let nombre = mostrado.map_or(tr("Sin preset"), |p| p.nombre.as_str());
    let (texto, tam_nombre) = l.ajustado(nombre, ancho, tam, 18.0, Letra::Titulo);
    let medido = l.ancho(&texto, tam_nombre, Letra::Titulo);
    l.recortar(p.m, y, p.x1 - p.m, h);
    if l.material.is_some() {
        texturas::banda(l, l.marco(p.m, y, p.x1 - p.m, h), nx + if e.editando_nombre { ancho } else { medido });
    } else {
        l.caja(p.m, y, p.x1 - p.m, h, GRANATE);
    }
    teatro(l, p, e);
    humo(l, p, e, gui.oraculo.pensando.is_some());
    l.alfa = tinta;
    l.disco(ix, iy, radio, TINTA);
    if let Some(t) = mostrado.and_then(|p| gui.icono(&p.id)) {
        l.retrato(&t, ix, iy, radio * (0.96 + 0.04 * tinta), (1.0 - tinta) * -0.12);
    }
    l.alfa = 1.0;
    l.aro(ix, iy, radio + 3.5, 1.6, CREMA);
    match (vigente, activo) {
        (Some(indice), Some(preset)) if e.editando_nombre => campo_nombre(l, e, gui, params, indice, preset, (nx, ny, ancho, tam)),
        _ => {
            l.alfa = tinta;
            let tam = tam_nombre;
            l.texto(&texto, nx + (1.0 - tinta) * 6.0, ny, tam, Letra::Titulo, CREMA, Align2::LEFT_CENTER);
            l.alfa = 1.0;

            if activo.is_some() && l.zona("nombre", nx, ny - tam * 0.6, medido, tam * 1.2, Sense::click()).clicked() {
                e.editando_nombre = true;
            }
        }
    }
    l.fluido = false;
    let (Some(indice), Some(preset)) = (vigente, activo) else {
        l.soltar();
        return;
    };
    l.alfa = tinta;
    let by = y + h * 0.76;
    let gabinete=mostrado.unwrap_or(preset).gabinete;
    let texto = tr(gabinete.nombre());
    let w = l.ancho(texto, 14.0, Letra::Texto) + 50.0;
    let alto = (32.0 / l.z).max(32.0);
    e.ancla = (nx, by + alto / 2.0);
    let r = l.zona("gabinete", nx, by - alto / 2.0, w, alto, Sense::click());
    let presion = e.suaves.presion(&r);
    let by = by + presion;
    let sobre = e.suaves.hacia("gabinete", 0, if r.hovered() { 1.0 } else { 0.0 }, RESPUESTA_S);
    l.caja(nx, by - 13.0, w, 26.0, mezclar(TINTA, SEPIA, sobre));
    gabinetes::dibujo(l, nx + 20.0, by, 0.66, gabinete, CREMA);
    l.texto(texto, nx + 38.0, by, 14.0, Letra::Texto, CREMA, Align2::LEFT_CENTER);
    if r.clicked() {
        e.selector = Some((indice, preset.id.clone()));
    }
    l.alfa = 1.0;
    let pendiente = gui.sin_guardar.contains_key(&preset.id);
    let v = e.suaves.hacia("guardar", 0, if pendiente { 1.0 } else { 0.0 }, CONTROL_S);
    if v > 0.02 {
        l.alfa = v * tinta;
        let w2 = l.ancho(tr("Guardar"), 14.0, Letra::Firme) + 28.0;
        let x = nx + w + 8.0 - (1.0 - v) * 10.0;
        let r = l.zona("guardar", x, by - 14.0, w2, 28.0, Sense::click());
        let by = by + e.suaves.presion(&r);
        let sobre = e.suaves.hacia("guardar", 1, if r.hovered() { 1.0 } else { 0.0 }, RESPUESTA_S);
        l.caja(x, by - 13.0, w2, 26.0, mezclar(CREMA, Color32::WHITE, sobre));
        l.texto(tr("Guardar"), x + w2 / 2.0, by, 14.0, Letra::Firme, GRANATE, Align2::CENTER_CENTER);
        l.alfa = 1.0;
        if pendiente && r.clicked() {
            guardar(params, estado, gui, setter, indice);
        }
    }
    l.soltar();
}

fn campo_nombre(
    l: &mut Lienzo,
    e: &mut Escena,
    gui: &mut EstadoGui,
    params: &MusaParams,
    indice: usize,
    preset: &Preset,
    (x, y, w, tam): (f32, f32, f32, f32),
) {
    let nuevo = gui.nombre.as_ref().is_none_or(|(id, _)| *id != preset.id);
    if nuevo {
        gui.nombre = Some((preset.id.clone(), preset.nombre.clone()));
    }
    let Some((_, texto)) = gui.nombre.as_mut() else { return };
    let marco = l.marco(x, y - tam * 0.66, w, tam * 1.3);
    let fuente = FontId::new(tam * l.z, egui::FontFamily::Name("titulo".into()));
    let campo = egui::TextEdit::singleline(texto).font(fuente).text_color(CREMA).frame(false).margin(egui::Margin::ZERO).char_limit(40);
    let r = l.ui.put(marco, campo);
    l.linea(&[(x, y + tam * 0.58), (x + w, y + tam * 0.58)], 1.4, CREMA);
    if nuevo {
        r.request_focus();
    }
    if r.lost_focus() {
        let cancelar = l.ui.input(|i| i.key_pressed(Key::Escape));
        let elegido = gui.nombre.take().map(|(_, t)| t.trim().to_string()).unwrap_or_default();
        e.editando_nombre = false;
        if !cancelar && !elegido.is_empty() && elegido != preset.nombre {
            renombrar_preset(gui, params, indice, preset, &elegido);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lista(
    l: &mut Lienzo,
    p: &Plano,
    e: &mut Escena,
    gui: &mut EstadoGui,
    params: &MusaParams,
    setter: &ParamSetter,
    presets: &[Preset],
    vigente: Option<usize>,
) {
    let (x, y, w) = (p.m, p.y, p.lista_w);
    if presets.is_empty() {
        l.texto(tr("Crea uno con +"), x, y + 18.0, 15.0, Letra::Texto, SEPIA, Align2::LEFT_CENTER);
        return;
    }
    let visibles = ((p.h - y - 12.0) / FILA).floor().max(1.0);
    let alto = visibles * FILA;
    let tope = (presets.len() as f32 * FILA - alto).max(0.0);
    let actual = vigente.unwrap_or(0) as f32;
    let mut meta = e.recorrido.unwrap_or((actual - (visibles / 2.0).floor()) * FILA).clamp(0.0, tope);
    let zona = l.marco(x, y, w, alto);
    let dentro = l.ui.rect_contains_pointer(zona);
    let rueda = if dentro { l.ui.input(|i| i.raw_scroll_delta.y) } else { 0.0 };
    if rueda != 0.0 {
        meta -= rueda / l.z * 1.4;
        e.ultima_rueda = e.t;
    } else if e.t - e.ultima_rueda > 0.14 {
        meta = (meta / FILA).round() * FILA;
    }
    if (e.t - e.cambio) < 0.05 && vigente.is_some() {
        meta = meta.clamp((actual + 1.0) * FILA - alto, actual * FILA);
    }
    meta = meta.clamp(0.0, tope);
    e.recorrido = Some(meta);
    let corrido = e.suaves.hacia("lista", 0, meta, ASIENTO_S);
    let marcada = e.suaves.hacia("lista", 1, actual * FILA, ASIENTO_S);
    l.recortar(x, y, w, alto);
    l.fluido = (corrido - meta).abs() > 0.05;
    for (i, preset) in presets.iter().enumerate() {
        let fy = y + i as f32 * FILA - corrido;
        if fy < y - FILA || fy > y + alto {
            continue;
        }
        let r = l.zona(("preset", i), x, fy, w, FILA, Sense::click());
        if r.clicked() {
            fijar_preset(params, setter, i as i32);
        }
        let sobre = e.suaves.hacia("fila", i, r.hovered() as u8 as f32, ASIENTO_S) + 0.45 * e.suaves.presion(&r);
        if sobre > 0.002 {
            l.caja(x, fy + 1.0, w, FILA - 2.0, mezclar(MARFIL, ARENA, sobre));
        }
        let icono = gui.icono(&preset.id);
        let (texto, tam) = l.ajustado(&preset.nombre, w - 58.0, 16.0, 13.0, Letra::Texto);
        let pendiente = gui.sin_guardar.contains_key(&preset.id);
        let pinta = |l: &Lienzo, color: Color32| {
            l.disco(x + 20.0, fy + 18.0, 12.0, TINTA);
            if let Some(t) = &icono {
                l.retrato(t, x + 20.0, fy + 18.0, 12.0, 0.0);
            }
            l.texto(&texto, x + 42.0 + sobre * 3.0, fy + 18.0, tam, Letra::Texto, color, Align2::LEFT_CENTER);
            if pendiente {
                l.disco(x + w - 10.0, fy + 18.0, 3.5, if color == CREMA { CREMA } else { GRANATE });
            }
        };
        pinta(l, TINTA);
        let cubierta = y + marcada - corrido;
        if vigente.is_some() && (cubierta - fy).abs() < FILA {
            let (arriba, abajo) = (fy.max(cubierta + 1.0), (fy + FILA).min(cubierta + FILA - 1.0));
            l.recortar(x, arriba, w, abajo - arriba);
            l.caja(x, fy, w, FILA, GRANATE);
            pinta(l, CREMA);
            l.soltar();
        }
    }
    l.fluido = false;
    l.soltar();
    let asoma = e.suaves.hacia("lista", 2, if dentro && tope > 0.0 { 1.0 } else { 0.0 }, CONTROL_S);
    if asoma > 0.02 {
        let total = presets.len() as f32 * FILA;
        l.alfa = asoma;
        l.redonda(x + w + 5.0, y + corrido / total * alto, 3.0, alto * alto / total, APAGADO, None);
        l.alfa = 1.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn anfora(
    l: &mut Lienzo,
    p: &Plano,
    e: &mut Escena,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
    vigente: Option<usize>,
    prendidos: [bool; PEDALES],
) {
    let cx = (p.m + p.lista_w + p.panel_x) / 2.0;
    let (y0, y1) = (p.y + 14.0, p.h - 26.0);
    let medidas = p.medidas(l.z);
    let dientes = medidas.dientes;
    let alto = y1 - y0;
    let bh = (alto - dientes) / PEDALES as f32;
    let medio = medidas.cuerpo.0 * 0.5;
    let rect = l.marco(cx - medio, y0, medio * 2.0, alto);
    let radio = |y: f32| medio * radio_vasija((y - y0) / alto);
    let filas = |a: f32, b: f32, n: usize| (0..=n).map(move |i| a + (b - a) * i as f32 / n as f32);

    for s in [-1.0, 1.0] {
        let (ay, by) = (y0 + bh * 0.62, y0 + bh * 3.25);
        let grueso = (medio * 0.062).max(9.0);
        let hombro = (cx + s * medio, ay + bh * 0.75);
        let mut asa = cubica((cx + s * (radio(ay) - 6.0), ay), (cx + s * medio * 0.72, ay - bh * 0.75), (cx + s * medio * 1.02, ay - bh * 0.35), hombro, 34);
        asa.extend(
            cubica(hombro, (cx + s * medio * 0.985, ay + bh * 1.55), (cx + s * medio * 0.86, by - bh * 0.55), (cx + s * (radio(by) - 9.0), by), 32)
                .into_iter()
                .skip(1),
        );
        l.linea(&asa, grueso, TINTA);
        l.linea(&asa, grueso * 0.28, BARRO);
        l.linea(&asa, 1.0, mezclar(BARRO, TIERRA, 0.68));
        for i in [4, 5, 6, 58, 59, 60] {
            let (x, y) = asa[i];
            let (a, b) = asa[i + 1];
            let t = grueso * 0.41 / (a - x).hypot(b - y);
            let (dx, dy) = ((y - b) * t, (a - x) * t);
            l.linea(&[(x - dx, y - dy), (x + dx, y + dy)], 1.05, BARRO);
        }
    }
    if let Some(m) = &l.material {
        l.esmalte(Some(&m.barro), rect, filas(y0, y1, 90).map(|y| (y, cx - radio(y), cx + radio(y))));
    } else {
        l.franja(cx, filas(y0, y1, 90).map(|y| (y, radio(y))), BARRO);
    }

    let mut brillos = [0.0; PEDALES];
    for (i, id) in ORDEN_CADENA.into_iter().enumerate() {
        let y = y0 + i as f32 * bh;
        let cy = y + bh / 2.0;
        let on = e.suaves.paso("franja", i, prendidos[i], PINCEL_S);
        brillos[i] = on;
        let a = radio(cy);
        let r = l.zona(("pedal", i), cx - a, y, 2.0 * a, bh, Sense::click());
        if r.clicked() {
            if gui.panel != Panel::Pedal {
                gui.panel = Panel::Pedal;
                e.elegido = i;
            } else if e.elegido == i {
                conmutar(params, estado, gui, setter, vigente, id, prendidos[i]);
            } else {
                e.elegido = i;
            }
        }
        let sobre = e.suaves.hacia("franja_sobre", i, r.hovered() as u8 as f32, ASIENTO_S);
        let presion = e.suaves.presion(&r);
        let extremo = radio(y).max(a).max(radio(y + bh));
        let frente = cx + (2.0 * on - 1.0) * (extremo + 1.0);
        if on > 0.0 {
            let n = if on < 1.0 { (bh * l.z * 1.4).ceil() as usize } else { 10 };
            let tramo = filas(y, y + bh, n).map(|yy| {
                let r = radio(yy);
                let u = (yy - cy) / bh;
                let punta = if on < 1.0 { texturas::cerdas(i, u) * 4.0 * on * (1.0 - on) } else { 0.0 };
                (yy, cx - r, (frente + punta).clamp(cx - r, cx + r))
            });
            l.esmalte(l.material.as_ref().map(|m| &m.barniz), rect, tramo);
        }
        if sobre > 0.002 || presion > 0.0 {
            let color = mezclar(BARRO, CREMA, 0.27);
            l.franja(cx, filas(y, y + bh, 10).map(|y| (y, radio(y))), color.gamma_multiply(0.08 * sobre + 0.09 * presion));
        }
        let tam = if bh < 37.0 { 14.5 } else { 16.5 };
        let hueco = l.ancho(tr(NOMBRES[i]), tam, Letra::Firme) / 2.0 + 11.0;
        let rf = (bh * 0.31).min(16.0);
        let lugar = Some(hueco + rf * 1.05).filter(|x| x + rf * 0.95 < a - 3.0);
        let gesto = e.gesto(i, prendidos[i], estado);
        let capa = |l: &Lienzo, g: &Gesto, figura: Color32, nombre: Color32| {
            if let Some(x) = lugar {
                for s in [-1.0, 1.0] {
                    dibujar(l, id, cx + s * x, cy, rf, figura, g);
                }
            }
            l.texto(tr(NOMBRES[i]), cx, cy, tam, Letra::Firme, nombre, Align2::CENTER_CENTER);
        };
        if on < 1.0 {
            if on > 0.0 {
                l.recortar(frente, y, cx + extremo - frente, bh);
            }
            capa(l, &Gesto::default(), TIERRA, LETRA_BARRO);
            if on > 0.0 {
                l.soltar();
            }
        }
        if on > 0.0 {
            if on < 1.0 {
                l.recortar(cx - extremo - 1.0, y, frente - cx + extremo + 1.0, bh);
            }
            capa(l, &gesto, BARRO, CREMA);
            if on < 1.0 {
                l.soltar();
            }
        }
    }
    for i in 0..=PEDALES {
        let y = y0 + i as f32 * bh;
        let entre = i > 0 && i < PEDALES;
        if entre && l.material.is_some() {
            continue;
        }
        let (g, tono) = if entre { (0.6, mezclar(BARRO, TINTA, 0.5)) } else { (1.6, TINTA) };
        l.franja(cx, filas(y - g, y + g, 1).map(|y| (y, radio(y))), tono);
        if entre {
            l.alfa = brillos[i - 1].max(brillos[i]);
            l.franja(cx, filas(y - 0.6, y + 0.6, 1).map(|y| (y, radio(y))), BARRO);
            l.alfa = 1.0;
        }
    }
    let pie = radio(y1 - dientes * 0.5) - 1.0;
    let cuantos = (pie * 2.0 / 13.0).round().max(6.0);
    let ancho_diente = pie * 2.0 / cuantos;
    for i in 0..cuantos as usize {
        let x = cx - pie + (i as f32 + 0.5) * ancho_diente;
        l.convexo(&[(x - ancho_diente * 0.42, y1), (x, y1 - dientes + 3.0), (x + ancho_diente * 0.42, y1)], TINTA);
    }
    let silueta: Vec<Punto> = filas(y0, y1, 90).map(|y| (cx + radio(y), y)).chain(filas(y1, y0, 90).map(|y| (cx - radio(y), y))).collect();
    l.contorno(&silueta, 2.6, TINTA);
    let labio = medio * 0.57;
    l.moldura(cx, &[(y0 - 11.0, labio), (y0 - 7.0, labio + 1.5), (y0 - 3.0, labio - 2.0), (y0 + 2.0, medio * 0.47)], TINTA);
    let cuentas = (labio * 2.0 / 9.0) as usize;
    for i in 0..cuentas {
        l.disco(cx + (i as f32 - (cuentas - 1) as f32 / 2.0) * 9.0, y0 - 6.5, 2.3, BARRO);
    }
    l.moldura(cx, &[(y1 - 1.0, medio * 0.41), (y1 + 4.0, medio * 0.43), (y1 + 9.0, medio * 0.56), (y1 + 15.0, medio * 0.56)], TINTA);

    let destino = gui.panel.indice(e.elegido);
    let inicial = *e.panel_inicial.get_or_insert(destino);
    for i in 0..PEDALES + 3 {
        let peso = e.suaves.desde("contenido", i, (i == inicial) as u8 as f32, (i == destino) as u8 as f32, CONTROL_S);
        if i >= PEDALES || peso <= 0.30 {
            continue;
        }
        let ancho = curva((peso - 0.30) * 1.9);
        let inicio = y0 + i as f32 * bh;
        for y in [inicio, inicio + bh] {
            l.franja(cx, filas(y - 1.5, y + 1.5, 1).map(|y| (y, radio(y) * ancho)), GRANATE);
        }
    }
}

fn interruptor(l: &mut Lienzo, e: &mut Escena, clave: &'static str, i: usize, x: f32, cy: f32, puesto: bool) -> bool {
    let r = l.zona((clave, i), x - 6.0, cy - 20.0, 64.0, 40.0, Sense::click());
    let presion = e.suaves.presion(&r);
    let v = e.suaves.hacia(clave, i, (puesto ^ r.clicked()) as u8 as f32, ASIENTO_S);
    l.redonda(x, cy - 14.0, 52.0, 28.0, mezclar(Color32::from_rgb(0xb7, 0xa7, 0x8f), GRANATE, v), None);
    l.disco(x + 14.0 + 24.0 * v, cy, 10.0 - presion * 1.4, CREMA);
    r.clicked()
}

#[allow(clippy::too_many_arguments)]
fn panel_pedal(
    l: &mut Lienzo,
    p: &Plano,
    e: &mut Escena,
    gui: &mut EstadoGui,
    params: &MusaParams,
    estado: &Estado,
    setter: &ParamSetter,
    vigente: Option<usize>,
    activo: Option<&Preset>,
    prendidos: [bool; PEDALES],
    k: usize,
) {
    let id = ORDEN_CADENA[k];
    let on = prendidos[k];
    let (x, y, w) = (p.panel_x, p.y, p.panel_w);
    l.texto(tr(NOMBRES[k]), x, y + 24.0, 28.0, Letra::Titulo, TINTA, Align2::LEFT_CENTER);
    l.alfa = 1.0;
    if interruptor(l, e, "prendido", k, x + w - 52.0, y + 23.0, on) {
        conmutar(params, estado, gui, setter, vigente, id, on);
    }
    let (Some(indice), Some(preset)) = (vigente, activo) else { return };
    let vacio = BTreeMap::new();
    let valores = preset.pedales.get(&id).map_or(&vacio, |c| &c.valores);
    let tipo = musa_catalogo::tipo_actual(id, valores);
    let elegible = |clave: &str| !matches!(ajustes::opciones(id, clave), [] | ["No", "Sí"]);
    let (listas, visibles): (Vec<_>, Vec<_>) =
        musa_catalogo::spec(id).params.iter().enumerate().filter(|(_, s)| musa_catalogo::aplica(s, tipo)).partition(|(_, s)| elegible(s.clave));
    let n = visibles.len();
    let columnas = if n > 4 || n == 3 { 3 } else { 2 };
    let filas = n.div_ceil(columnas);
    let celda = w / columnas as f32;
    let mut arriba = y + 62.0;
    for (indice_parametro, spec) in listas {
        let opciones = ajustes::opciones(id, spec.clave);
        let actual = valores.get(spec.clave).copied().unwrap_or(spec.defecto);
        if let Some(valor) = botonera(l, e, (indice_parametro * PEDALES + k) * 8, (x, arriba - 8.0, w), opciones, actual) {
            editar_valor(params, estado, gui, indice, id, spec.clave, valor);
        }
        arriba += filas_de(opciones.len()) as f32 * ALTO_OPCION + 6.0;
    }
    let alto = ((p.h - arriba - 8.0) / filas.max(2) as f32).min(150.0);
    let radio = (celda * 0.29).min((alto - 50.0) * 0.5).min(42.0);
    let encendida = e.suaves.hacia("perillas", k, if on { 1.0 } else { 0.0 }, CONTROL_S);
    for (i, (indice_parametro, spec)) in visibles.into_iter().enumerate() {
        let resto = n % columnas;
        let centrado = if resto > 0 && i >= n - resto { (columnas - resto) as f32 / 2.0 } else { 0.0 };
        let (columna, fila) = match id {
            PedalId::Octavador => (i / 2, if i == 4 { 1 } else { i % 2 }),
            _ => (i % columnas, i / columnas),
        };
        let centrado = if id == PedalId::Octavador { 0.0 } else { centrado };
        let cx = x + (columna as f32 + 0.5 + centrado) * celda;
        let cy = arriba + radio + 4.0 + fila as f32 * alto;
        let actual = valores.get(spec.clave).copied().unwrap_or(spec.defecto);
        let i = indice_parametro * PEDALES + k;
        let nivel = spec.clave.strip_prefix("intervalo_").and_then(|voz| valores.get(&format!("nivel_{voz}")));
        let suena = e.suaves.hacia("voz", i, if nivel.is_some_and(|n| *n <= 0.0) { 0.0 } else { 1.0 }, CONTROL_S);
        let mut nuevo = None;
        let etiqueta_y;
        if !ajustes::opciones(id, spec.clave).is_empty() {
            if interruptor(l, e, "opcion", i, cx - 26.0, cy, actual >= 0.5) {
                nuevo = Some(if actual >= 0.5 { 0.0 } else { 1.0 });
            }
            etiqueta_y = cy + 30.0;
        } else {
            nuevo = perilla(l, e, i, (cx, cy), radio, spec, actual, encendida * suena);
            let valor = nuevo.unwrap_or(actual);
            if spec.clave.starts_with("intervalo") {
                pintar_intervalo(l, valor.round() as i32, (cx, cy + radio + 15.0), celda - 4.0, mezclar(APAGADO, TINTA, suena));
            } else {
                let (texto, tam) = l.ajustado(&corto(&ajustes::formato(spec, valor)), celda - 6.0, 21.0, 13.0, Letra::Firme);
                l.texto(&texto, cx, cy + radio + 15.0, tam, Letra::Firme, TINTA, Align2::CENTER_CENTER);
            }
            etiqueta_y = cy + radio + 35.0;
        }
        let (texto, tam) = l.ajustado(tr(spec.nombre), celda - 3.0, 14.0, 11.0, Letra::Texto);
        l.texto(&texto, cx, etiqueta_y, tam, Letra::Texto, Color32::from_rgb(0x4a, 0x35, 0x2b), Align2::CENTER_CENTER);
        l.alfa = 1.0;
        if let Some(valor) = nuevo.filter(|v| *v != actual) {
            editar_valor(params, estado, gui, indice, id, spec.clave, valor);
        }
    }
}

fn columnas_de(cuantas: usize) -> usize {
    if cuantas == 4 {
        2
    } else {
        cuantas.min(3)
    }
}

fn filas_de(cuantas: usize) -> usize {
    cuantas.div_ceil(columnas_de(cuantas))
}

fn botonera(l: &mut Lienzo, e: &mut Escena, base: usize, (x, y, w): (f32, f32, f32), opciones: &[&str], actual: f32) -> Option<f32> {
    let elegida = actual.round().max(0.0) as usize;
    let mut nuevo = None;
    for (i, opcion) in opciones.iter().enumerate() {
        let columnas = columnas_de(opciones.len());
        let ancho = w / columnas as f32;
        let (bx, by) = (x + (i % columnas) as f32 * ancho, y + (i / columnas) as f32 * ALTO_OPCION);
        let r = l.zona(("opcion_tipo", base + i), bx, by, ancho, ALTO_OPCION, Sense::click());
        let presion = e.suaves.presion(&r);
        let puesta = (i == elegida) as u8 as f32;
        let sobre = e.suaves.hacia("opcion_sobre", base + i, if r.hovered() { 1.0 } else { 0.0 }, RESPUESTA_S);
        l.redonda(
            bx + 2.0,
            by + 3.0 + presion * 1.4,
            ancho - 4.0,
            ALTO_OPCION - 6.0 - presion * 1.4,
            mezclar(mezclar(ARENA, ARENA_VIVA, sobre), GRANATE, puesta),
            None,
        );
        let (texto, tam) = l.ajustado(tr(opcion), ancho - 16.0, 15.0, 10.5, Letra::Firme);
        l.texto(&texto, bx + ancho / 2.0, by + ALTO_OPCION / 2.0 + presion, tam, Letra::Firme, mezclar(TINTA, CREMA, puesta), Align2::CENTER_CENTER);
        if r.clicked() && i != elegida {
            nuevo = Some(i as f32);
        }
    }
    nuevo
}

#[allow(clippy::too_many_arguments)]
pub(super) fn pastilla(l: &mut Lienzo, e: &mut Escena, i: usize, (cx, cy): Punto, w: f32, opciones: &[&str], actual: f32) -> Option<f32> {
    let r = l.zona(("pastilla", i), cx - w / 2.0, cy - 19.0, w, 38.0, Sense::click());
    let cy = cy + e.suaves.presion(&r);
    let sobre = e.suaves.hacia("pastilla", i, if r.hovered() { 1.0 } else { 0.0 }, CONTROL_S);
    l.redonda(cx - w / 2.0, cy - 19.0, w, 38.0, mezclar(ARENA, ARENA_VIVA, sobre), Some((1.4, TINTA)));
    for s in [-1.0, 1.0] {
        l.linea(&[(cx + s * (w / 2.0 - 12.0), cy - 4.5), (cx + s * (w / 2.0 - 7.5), cy), (cx + s * (w / 2.0 - 12.0), cy + 4.5)], 1.8, GRANATE);
    }
    let elegida = (actual.round().max(0.0) as usize).min(opciones.len() - 1);
    let (texto, tam) = l.ajustado(opciones[elegida], w - 30.0, 17.0, 11.0, Letra::Firme);
    l.texto(&texto, cx, cy, tam, Letra::Firme, TINTA, Align2::CENTER_CENTER);
    l.alfa = 1.0;
    let rueda = if r.hovered() { l.ui.input(|i| i.raw_scroll_delta.y) } else { 0.0 };
    let paso = match r.interact_pointer_pos().filter(|_| r.clicked()) {
        Some(pos) if pos.x < l.punto((cx - w * 0.25, 0.0)).x => -1,
        Some(_) => 1,
        None if rueda != 0.0 => -rueda.signum() as i32,
        None => return None,
    };
    Some((elegida as i32 + paso).rem_euclid(opciones.len() as i32) as f32)
}

#[allow(clippy::too_many_arguments)]
fn perilla(l: &mut Lienzo, e: &mut Escena, i: usize, (cx, cy): Punto, r: f32, spec: &ParamSpec, actual: f32, encendida: f32) -> Option<f32> {
    let zona = l.zona(("perilla", i), cx - r - 6.0, cy - r - 6.0, 2.0 * r + 12.0, 2.0 * r + 44.0, Sense::click_and_drag());
    let presion = e.suaves.presion(&zona);
    let sobre = e.suaves.hacia("perilla_sobre", i, (zona.hovered() || zona.dragged()) as u8 as f32, ASIENTO_S);
    let mut nuevo = None;
    if zona.drag_started() {
        e.arrastre = ajustes::posicion(spec, actual);
    }
    if zona.dragged() {
        let d = zona.drag_delta();
        let fino = if l.ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        e.arrastre = (e.arrastre + (d.x - d.y) / (l.z * 190.0) * fino).clamp(0.0, 1.0);
        nuevo = Some(ajustes::desde_posicion(spec, e.arrastre));
    } else if zona.double_clicked() {
        nuevo = Some(spec.defecto);
    } else if zona.has_focus() && e.selector.is_none() {
        l.ui.memory_mut(|m| m.set_focus_lock_filter(zona.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        let pasos = l.ui.input_mut(|entrada| {
            let mut paso = 0;
            for (tecla, signo) in [(Key::ArrowRight, 1), (Key::ArrowUp, 1), (Key::ArrowLeft, -1), (Key::ArrowDown, -1)] {
                if entrada.consume_key(egui::Modifiers::NONE, tecla) {
                    paso += signo;
                }
            }
            paso
        });
        if pasos != 0 {
            nuevo = Some(ajustes::redondear(spec, actual + pasos as f32 * ajustes::incremento_rueda(spec)));
        }
    }
    if nuevo.is_none() && zona.hovered() {
        let rueda = l.ui.input(|i| i.raw_scroll_delta.y);
        if rueda != 0.0 {
            nuevo = Some(ajustes::redondear(spec, actual + rueda.signum() * ajustes::incremento_rueda(spec)));
        }
    }
    let v = ajustes::posicion(spec, nuevo.unwrap_or(actual));
    let a = GIRO_DESDE + GIRO * v;
    l.arco((cx, cy), (r, r), GIRO_DESDE, GIRO_DESDE + GIRO, 5.0, LINO);
    let origen = if spec.min < 0.0 && spec.max > 0.0 { ajustes::posicion(spec, 0.0) } else { 0.0 };
    if (v - origen).abs() > 0.004 {
        let desde = GIRO_DESDE + GIRO * origen;
        l.arco((cx, cy), (r, r), desde.min(a), desde.max(a), 5.0 + sobre * 1.5, mezclar(APAGADO, GRANATE, encendida));
    }
    l.disco(cx, cy, r * (0.68 + sobre * 0.03 - presion * 0.035), mezclar(Color32::from_rgb(0x6d, 0x5b, 0x4d), TINTA, encendida));
    if let Some(m) = &l.material {
        let radio = r * (0.68 + sobre * 0.03 - presion * 0.035);
        l.retrato(&m.torno, cx, cy, radio, a);
        l.arco((cx, cy), (radio - 1.5, radio - 1.5), 3.25, 5.47, 1.2, BARRO.gamma_multiply(0.23));
        l.aro(cx, cy, radio - 3.0, 0.9, Color32::BLACK.gamma_multiply(0.46));
    }
    let (s, c) = a.sin_cos();
    let marca = [(cx + c * r * 0.16, cy + s * r * 0.16), (cx + c * r * 0.6, cy + s * r * 0.6)];
    l.trazo(&marca, 5.6, Color32::from_rgb(20, 12, 10));
    l.trazo(&marca, 3.5, BARRO);
    l.linea(&marca, 0.95, TIERRA);
    l.linea(&[(cx + c * r * 0.72, cy + s * r * 0.72), (cx + c * r * 0.87, cy + s * r * 0.87)], 3.0, TINTA);
    nuevo
}

fn panel_afinador(l: &mut Lienzo, p: &Plano, e: &mut Escena, gui: &mut EstadoGui, estado: &Estado) {
    let fs = estado.frecuencia.load(Ordering::Relaxed);
    if fs > 0.0 && !l.inactivo {
        gui.afinador.actualizar(afinador::detectar(&estado.escucha.ultimas(fs), fs));
    }
    let sonando = gui.afinador.vista.is_some();
    let afinada = sonando && gui.afinador.cents.abs() < 4.0;
    let cx = p.panel_x + p.panel_w / 2.0;
    let r = (p.panel_w * 0.42).min((p.h - p.y) * 0.36);
    let cy = p.y + r + 26.0;
    let angulo = |cents: f32| PI * 1.5 + (cents / 50.0).clamp(-1.0, 1.0) * PI * 0.4;
    l.arco((cx, cy), (r, r), angulo(-50.0), angulo(50.0), 3.0, LINO);
    for n in -5i32..=5 {
        let (s, c) = angulo(n as f32 * 10.0).sin_cos();
        let largo = if n == 0 { 0.8 } else { 0.92 };
        l.linea(&[(cx + c * r * largo, cy + s * r * largo), (cx + c * r, cy + s * r)], if n == 0 { 3.5 } else { 1.5 }, if n == 0 { GRANATE } else { APAGADO });
    }
    let verde = e.suaves.hacia("afinada", 0, if afinada { 1.0 } else { 0.0 }, CONTROL_S);
    let hay = e.suaves.hacia("afinada", 1, if sonando { 1.0 } else { 0.0 }, CONTROL_S);
    let cents = e.suaves.hacia("afinada", 2, if sonando { gui.afinador.cents } else { 0.0 }, RESPUESTA_S);
    let (s, c) = angulo(cents).sin_cos();
    l.alfa = hay;
    pua(l, cx + c * r * 1.0, cy + s * r * 1.0, 11.0 + 3.0 * verde, mezclar(TINTA, GRANATE, verde));
    l.alfa = 1.0;
    let nota = if sonando { gui.afinador.nota.as_str() } else { "–" };
    l.texto(nota, cx, cy - r * 0.2, r * 0.62, Letra::Titulo, mezclar(mezclar(APAGADO, TINTA, hay), GRANATE, verde), Align2::CENTER_CENTER);
    if sonando {
        let texto = if afinada { "0".into() } else { format!("{:+.0}", gui.afinador.cents) };
        l.texto(&texto, cx, cy + r * 0.22, 22.0, Letra::Firme, SEPIA, Align2::CENTER_CENTER);
    }
    let y = cy + r * 0.22 + 58.0;
    let silenciar = estado.silenciar.load(Ordering::Relaxed);
    if interruptor(l, e, "silenciar", 0, cx - 26.0, y, silenciar) {
        estado.silenciar.store(!silenciar, Ordering::Relaxed);
    }
    l.texto(tr("Silenciar"), cx, y + 30.0, 14.0, Letra::Texto, SEPIA, Align2::CENTER_CENTER);
}

fn elegir_idioma(l: &mut Lienzo, gui: &mut EstadoGui, derecha: f32, y: f32) {
    let (otro, texto) = match idioma::actual() {
        Idioma::Es => (Idioma::En, "EN"),
        Idioma::En => (Idioma::Es, "ES"),
    };
    let r = l.zona("idioma", derecha - 34.0, y - 18.0, 34.0, 36.0, Sense::click());
    l.texto(texto, derecha, y + 2.0, 15.0, Letra::Firme, if r.hovered() || r.has_focus() { TINTA } else { GRANATE }, Align2::RIGHT_CENTER);
    if r.clicked() {
        if let Err(error) = idioma::cambiar(otro) {
            gui.avisar(format!("No se pudo guardar: {error}"));
        }
    }
}

fn repartir(total: usize, entradas: usize, salidas: usize) -> [usize; 2] {
    let arriba = entradas.min(total.saturating_sub(salidas.min(total / 2)));
    [arriba, salidas.min(total - arriba)]
}

fn panel_ajustes(l: &mut Lienzo, p: &Plano, e: &mut Escena, gui: &mut EstadoGui) {
    let (x, w) = (p.panel_x, p.panel_w);
    let mut y = p.y + 24.0;
    if gui.solo.is_some() {
        let mut tx = x;
        for (ia, texto) in [(false, "Audio"), (true, tr("Oráculo"))] {
            let ancho = l.ancho(texto, 28.0, Letra::Titulo);
            let r = l.zona(("seccion", ia), tx, y - 20.0, ancho, 40.0, Sense::click());
            let puesta = e.suaves.hacia("seccion", ia as usize, if gui.oraculo.en_ajustes == ia { 1.0 } else { 0.0 }, CONTROL_S);
            l.texto(texto, tx, y, 28.0, Letra::Titulo, mezclar(if r.hovered() { SEPIA } else { APAGADO }, TINTA, puesta), Align2::LEFT_CENTER);
            l.alfa = puesta;
            l.caja(tx, y + 18.0, ancho, 2.0, GRANATE);
            l.alfa = 1.0;
            if r.clicked() {
                gui.oraculo.en_ajustes = ia;
            }
            tx += ancho + 22.0;
        }
    } else {
        l.texto(tr("Oráculo"), x, y, 28.0, Letra::Titulo, TINTA, Align2::LEFT_CENTER);
    }
    elegir_idioma(l, gui, x + w, y);
    y += 46.0;
    if gui.solo.is_none() || gui.oraculo.en_ajustes {
        oraculo::panel_ia(l, (x, y, w), e, gui);
        return;
    }
    let Some(solo) = gui.solo.as_ref() else { return };
    let mut elegido = None;
    let caben = ((p.h - y - 112.0) / RENGLON_AUDIO).floor().max(2.0) as usize;
    let filas = repartir(caben, solo.informe.entradas.len(), solo.informe.salidas.len());
    for (k, captura) in [true, false].into_iter().enumerate() {
        let (lista, actual) = if captura { (&solo.informe.entradas, &solo.ajustes.entrada) } else { (&solo.informe.salidas, &solo.ajustes.salida) };
        l.texto(if captura { tr("Entrada") } else { tr("Salida") }, x, y, 20.0, Letra::Titulo, TINTA, Align2::LEFT_CENTER);
        y += 30.0;
        let sobran = (lista.len() - filas[k]) as f32;
        let alto = filas[k] as f32 * RENGLON_AUDIO;
        let marcado = lista.iter().position(|d| actual.as_deref() == Some(d.nodo.as_str())).unwrap_or(0);
        let mut corrido = e.aparatos[k].unwrap_or((marcado + 1).saturating_sub(filas[k]) as f32).clamp(0.0, sobran);
        if sobran > 0.0 {
            if !l.inactivo && l.ui.rect_contains_pointer(l.marco(x, y - 17.0, w, alto)) {
                let rueda = l.ui.input(|i| i.raw_scroll_delta.y);
                if rueda != 0.0 {
                    corrido = (corrido - rueda / 30.0).clamp(0.0, sobran);
                    e.aparatos[k] = Some(corrido);
                }
            }
            let largo = (alto * filas[k] as f32 / lista.len() as f32).max(14.0);
            l.caja(x + w + 4.0, y - 17.0 + (alto - largo) * corrido / sobran, 3.0, largo, GRANATE);
        }
        for (i, d) in lista.iter().enumerate().skip(corrido.round() as usize).take(filas[k]) {
            let puesto = actual.as_deref() == Some(d.nodo.as_str());
            let r = l.zona(("audio", captura, i), x, y - 16.0, w, 32.0, Sense::click());
            if puesto || r.hovered() {
                l.caja(x, y - 16.0, w, 32.0, if puesto { GRANATE } else { ARENA });
            }
            let (texto, tam) = l.ajustado(tr(&d.nombre), w - 24.0, 15.0, 12.0, Letra::Texto);
            l.texto(&texto, x + 12.0, y, tam, Letra::Texto, if puesto { CREMA } else { TINTA }, Align2::LEFT_CENTER);
            if r.clicked() && !puesto {
                elegido = Some((captura, d.clone()));
            }
            y += RENGLON_AUDIO;
        }
        y += 14.0;
    }
    if let Some(texto) = &solo.informe.aviso {
        let (texto, tam) = l.ajustado(&traducir(texto), w, 14.0, 11.0, Letra::Texto);
        l.texto(&texto, x, y, tam, Letra::Texto, GRANATE, Align2::LEFT_CENTER);
    } else if let Some([total, entrada, salida]) = solo.informe.retraso_ms {
        let texto = [("{total}", total), ("{entrada}", entrada), ("{salida}", salida)]
            .iter()
            .fold(tr("Retraso aproximado: {total} ms (entrada {entrada}, salida {salida})").to_string(), |t, (hueco, ms)| t.replace(hueco, &format!("{ms:.0}")));
        l.texto(&texto, x, y, 14.0, Letra::Texto, SEPIA, Align2::LEFT_CENTER);
    }
    if let Some((captura, d)) = elegido {
        solo_elegir(gui, captura, d);
    }
}

fn aviso(l: &mut Lienzo, p: &Plano, gui: &EstadoGui) {
    let Some((texto, momento)) = &gui.aviso else { return };
    let v = momento.elapsed().as_secs_f32();
    if v > 3.0 {
        return;
    }
    let w = l.ancho(texto, 14.0, Letra::Texto) + 32.0;
    l.alfa = llegada(v / 0.25) * (1.0 - curva((v - 2.5) / 0.5));
    l.redonda((p.w - w) / 2.0, p.h - 46.0, w, 32.0, TINTA, None);
    l.texto(texto, p.w / 2.0, p.h - 30.0, 14.0, Letra::Texto, CREMA, Align2::CENTER_CENTER);
    l.alfa = 1.0;
}
