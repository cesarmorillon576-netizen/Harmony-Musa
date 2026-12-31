use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use musa_catalogo::{Gabinete, ParamSpec, PedalConfig, PedalId, Preset, ORDEN_CADENA, PEDALES};
use nih_plug::prelude::*;
use nih_plug_egui::create_egui_editor;
use nih_plug_egui::egui::{self, Align2, Color32, Context, FontId, Sense, TextureHandle, Ui, Vec2};
use nih_plug_egui::resizable_window::ResizableWindow;

use crate::afinador;
use crate::ajustes;
use crate::iconos;
use crate::idioma::{self, tr, traducir, Idioma};
use crate::oraculo::{AjustesOraculo, Tarea};
use crate::params::{Modo, MusaParams, SALIDA_MAXIMA_DB, SALIDA_MINIMA_DB};
use crate::presets::{calibrar, dir_presets};
use crate::{recargar_presets, Estado};

mod escena;
mod figuras;
mod gabinetes;
mod lienzo;
mod oraculo;
mod publico;
mod texturas;
#[cfg(test)]
mod retrato;

use escena::{Escena, Panel};

pub const ANCHO: u32 = 1_100;
pub const ALTO: u32 = 700;
pub const ALTO_PLUGIN: u32 = 600;

const DESCARTE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct EstadoGui {
    texturas: texturas::Horno,
    rutas: HashMap<String, PathBuf>,
    iconos: HashMap<String, TextureHandle>,
    recalibrar: BTreeMap<String, Instant>,
    calibrando: Option<(String, Option<Tarea<f32>>)>,
    cargando: Option<Mutex<mpsc::Receiver<(String, egui::ColorImage)>>>,
    sin_guardar: BTreeMap<String, String>,
    aviso: Option<(String, Instant)>,
    descartar: Option<(Instant, BTreeMap<String, String>)>,
    presets: Arc<Vec<Preset>>,
    nombre: Option<(String, String)>,
    afinador: Lectura,
    solo: Option<SoloGui>,
    panel: Panel,
    escena: Escena,
    oraculo: oraculo::Oraculo,
}

#[derive(Default)]
struct Lectura {
    nota: String,
    cents: f32,
    vista: Option<Instant>,
}

impl Lectura {
    fn actualizar(&mut self, hz: Option<f32>) {
        let Some(hz) = hz else {
            if self.vista.is_some_and(|t| t.elapsed() > Duration::from_millis(1_500)) {
                *self = Self::default();
            }
            return;
        };
        let (nota, cents) = afinador::nota(hz);
        if nota == self.nota {
            self.cents += 0.3 * (cents - self.cents);
        } else {
            self.nota = nota;
            self.cents = cents;
        }
        self.vista = Some(Instant::now());
    }
}

struct SoloGui {
    ajustes: crate::solo::AjustesSolo,
    vigia: crate::vigia::Vigia,
    informe: crate::vigia::Informe,
    escribir: Option<Instant>,
}

fn impedimento_para_nuevo(gui: &EstadoGui) -> Option<String> {
    gui.sin_guardar
        .values()
        .next()
        .map(|nombre| tr("Guarda \"{nombre}\" primero, o pulsa Recargar para descartarlo").replace("{nombre}", nombre))
}

fn reencontrar(presets: &[Preset], id: Option<&str>, indice: i32) -> Option<i32> {
    let ultimo = presets.len().checked_sub(1)? as i32;
    let mismo = id.and_then(|id| presets.iter().position(|p| p.id == id)).map(|i| i as i32);
    Some(mismo.unwrap_or(indice.clamp(0, ultimo)))
}

fn fijar_preset(params: &MusaParams, setter: &ParamSetter, indice: i32) {
    setter.begin_set_parameter(&params.preset);
    setter.set_parameter(&params.preset, indice);
    setter.end_set_parameter(&params.preset);
}

fn elegir_gabinete(params: &MusaParams, estado: &Estado, gui: &mut EstadoGui, indice: usize, gabinete: Gabinete) {
    if let Ok(mut presets) = params.presets.write() {
        if let Some(preset) = presets.get_mut(indice) {
            preset.gabinete = gabinete;
            gui.sin_guardar.insert(preset.id.clone(), preset.nombre.clone());
        }
    }
    estado.ediciones.fetch_add(1, Ordering::Release);
    pedir_calibracion(params, gui, indice, Duration::ZERO);
}

fn solo_inicio(gui: &mut EstadoGui, params: &Arc<MusaParams>, estado: &Arc<Estado>, setter: &ParamSetter) {
    if gui.solo.is_some() || !crate::solo::es_solo() {
        return;
    }
    let guardados = crate::solo::AjustesSolo::leer();
    let ajustes = match guardados {
        Some(a) => {
            fijar_volumen(&params.entrada, setter, a.entrada_db);
            fijar_volumen(&params.salida, setter, a.salida_db);
            let presets = params.presets.read().map(|p| p.clone()).unwrap_or_default();
            fijar_preset(params, setter, a.indice(&presets));
            a
        }
        None => crate::solo::AjustesSolo {
            entrada_db: params.entrada.value(),
            salida_db: params.salida.value(),
            preset: params.preset.value(),
            preset_id: None,
            entrada: crate::solo::por_defecto(true),
            salida: crate::solo::por_defecto(false),
        },
    };
    gui.solo = Some(SoloGui {
        vigia: crate::vigia::Vigia::nuevo(ajustes.entrada.clone(), ajustes.salida.clone(), params, estado),
        ajustes,
        informe: Default::default(),
        escribir: None,
    });
}

fn solo_mantener(gui: &mut EstadoGui, params: &MusaParams) {
    let Some(solo) = gui.solo.as_mut() else { return };
    if let Some(informe) = solo.vigia.informe() {
        solo.informe = informe;
    }
    let actuales = (params.entrada.value(), params.preset.value(), params.salida.value());
    if actuales != (solo.ajustes.entrada_db, solo.ajustes.preset, solo.ajustes.salida_db) || solo.ajustes.preset_id.is_none() {
        solo.ajustes.entrada_db = actuales.0;
        solo.ajustes.salida_db = actuales.2;
        solo.ajustes.preset = actuales.1;
        let id = params.presets.read().ok().and_then(|p| p.get(actuales.1.max(0) as usize).map(|p| p.id.clone()));
        if id.is_some() {
            solo.escribir = Some(Instant::now() + Duration::from_millis(600));
        }
        solo.ajustes.preset_id = id;
    }
    if solo.escribir.is_some_and(|t| Instant::now() >= t) {
        solo.escribir = None;
        solo.ajustes.guardar();
    }
}

fn solo_elegir(gui: &mut EstadoGui, captura: bool, d: crate::solo::Dispositivo) {
    let Some(solo) = gui.solo.as_mut() else { return };
    solo.vigia.elegir(captura, &d);
    if captura {
        solo.ajustes.entrada = Some(d.nodo);
    } else {
        solo.ajustes.salida = Some(d.nodo);
    }
    solo.ajustes.guardar();
}

impl EstadoGui {
    fn recargar(&mut self, params: &MusaParams, estado: &Estado, manda_el_disco: bool) {
        recargar_presets(params, manda_el_disco);
        estado.recargas.fetch_add(1, Ordering::Release);
        crate::nuevo::completar_iconos(&dir_presets());
        self.rutas = iconos::rutas_por_id(&dir_presets());
        self.iconos.retain(|id, _| self.rutas.contains_key(id));
        self.traer_iconos();
        self.sin_guardar.clear();
        if let Some((id, _)) = self.calibrando.take() {
            self.recalibrar.insert(id, Instant::now());
        }
    }

    fn abrir(&mut self, params: &MusaParams, estado: &Estado) {
        self.iconos.clear();
        self.texturas = texturas::Horno::default();
        self.oraculo.ajustes = AjustesOraculo::leer();
        if self.sin_guardar.is_empty() {
            self.recargar(params, estado, false);
        } else {
            self.traer_iconos();
        }
    }

    fn recargar_y_volver(&mut self, params: &MusaParams, estado: &Estado, setter: &ParamSetter) {
        let indice = params.preset.value();
        let id = params.presets.read().ok().and_then(|p| p.get(indice.max(0) as usize).map(|p| p.id.clone()));
        self.recargar(params, estado, true);
        let nuevo = params.presets.read().ok().and_then(|p| reencontrar(&p, id.as_deref(), indice));
        if let Some(nuevo) = nuevo.filter(|n| *n != indice) {
            fijar_preset(params, setter, nuevo);
        }
    }

    fn pedir_recarga(&mut self, params: &MusaParams, estado: &Estado, setter: &ParamSetter) {
        let confirmado = self.descartar.take().is_some_and(|(t, avisados)| t.elapsed() < DESCARTE && avisados == self.sin_guardar);
        if self.sin_guardar.is_empty() || confirmado {
            return self.recargar_y_volver(params, estado, setter);
        }
        self.descartar = Some((Instant::now(), self.sin_guardar.clone()));
        self.avisar(match self.sin_guardar.len() {
            1 => tr("Hay 1 preset sin guardar, pulsa otra vez para descartarlo").to_string(),
            n => tr("Hay {n} presets sin guardar, pulsa otra vez para descartarlos").replace("{n}", &n.to_string()),
        });
    }

    fn avisar(&mut self, texto: impl Into<String>) {
        self.aviso = Some((traducir(&texto.into()), Instant::now()));
    }

    fn carpeta(&self, preset: &Preset) -> PathBuf {
        if let Some(carpeta) = self
            .rutas
            .get(&preset.id)
            .and_then(|ruta| ruta.parent().map(Path::to_path_buf))
            .filter(|carpeta| !musa_catalogo::es_ajena(carpeta, preset))
        {
            return carpeta;
        }
        let base = musa_catalogo::slug(&preset.nombre);
        let carpeta = dir_presets().join(&base);
        if musa_catalogo::es_ajena(&carpeta, preset) {
            let sufijo: String = preset.id.chars().take(8).collect();
            dir_presets().join(format!("{base}-{sufijo}"))
        } else {
            carpeta
        }
    }

    fn traer_iconos(&mut self) {
        let (envia, recibe) = mpsc::channel();
        self.cargando = Some(Mutex::new(recibe));
        let rutas: Vec<_> = self.rutas.iter().map(|(id, ruta)| (id.clone(), ruta.clone())).collect();
        std::thread::spawn(move || {
            for (id, ruta) in rutas {
                if let Some(imagen) = iconos::leer(&ruta) {
                    if envia.send((id, imagen)).is_err() {
                        return;
                    }
                }
            }
        });
    }

    fn recibir_iconos(&mut self, ctx: &Context) {
        let Some((id, imagen)) = self.cargando.as_mut().and_then(|r| r.get_mut().ok()?.try_recv().ok()) else { return };
        let textura = ctx.load_texture(format!("icono-{id}"), imagen, egui::TextureOptions::LINEAR);
        self.iconos.insert(id, textura);
    }

    fn icono(&self, id: &str) -> Option<TextureHandle> {
        self.iconos.get(id).cloned()
    }
}

fn fijar_volumen(param: &FloatParam, setter: &ParamSetter, db: f32) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, db);
    setter.end_set_parameter(param);
}

fn fijar_modo(param: &EnumParam<Modo>, setter: &ParamSetter, modo: Modo) {
    if param.value() != modo {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, modo);
        setter.end_set_parameter(param);
    }
}

fn crear_preset(gui: &mut EstadoGui, params: &MusaParams, estado: &Estado, setter: &ParamSetter, presets: &[Preset]) -> bool {
    let creado = match impedimento_para_nuevo(gui) {
        Some(motivo) => Err(motivo),
        None => crate::nuevo::crear(&dir_presets(), presets),
    };
    match creado {
        Err(error) => {
            gui.avisar(error);
            false
        }
        Ok((_, nuevo)) => {
            gui.recargar(params, estado, false);
            let indice = params.presets.read().ok().and_then(|lista| lista.iter().position(|p| p.id == nuevo.id));
            if let Some(indice) = indice {
                fijar_preset(params, setter, indice as i32);
            }
            indice.is_some()
        }
    }
}

fn renombrar_preset(gui: &mut EstadoGui, params: &MusaParams, indice: usize, preset: &Preset, nombre: &str) {
    let carpeta = gui.carpeta(preset);
    let mut en_disco = musa_catalogo::leer_preset(&carpeta.join("preset.json")).unwrap_or_else(|_| preset.clone());
    if let Err(error) = crate::nuevo::renombrar(&carpeta, &mut en_disco, nombre) {
        gui.avisar(error);
        return;
    }
    if let Ok(mut lista) = params.presets.write() {
        if let Some(p) = lista.get_mut(indice) {
            p.nombre.clone_from(&en_disco.nombre);
        }
    }
    if let Some(pendiente) = gui.sin_guardar.get_mut(&preset.id) {
        *pendiente = en_disco.nombre;
    }
    gui.rutas.insert(preset.id.clone(), carpeta.join("icono.png"));
    gui.traer_iconos();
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
            gui.sin_guardar.insert(preset.id.clone(), preset.nombre.clone());
        }
    }
    estado.ediciones.fetch_add(1, Ordering::Release);
    pedir_calibracion(params, gui, indice, Duration::from_millis(350));
}

fn pedir_calibracion(params: &MusaParams, gui: &mut EstadoGui, indice: usize, espera: Duration) {
    let id = params.presets.read().ok().and_then(|p| p.get(indice).map(|p| p.id.clone()));
    if let Some(id) = id {
        gui.recalibrar.insert(id, Instant::now() + espera);
        fijar_calibracion(params, 0);
    }
}

fn fijar_calibracion(params: &MusaParams, version: u32) {
    if let Ok(mut actual) = params.calibracion.write() {
        *actual = version;
    }
}

fn recalibrar_pendiente(params: &MusaParams, estado: &Estado, gui: &mut EstadoGui) {
    if let Some((id, nivel)) = gui.calibrando.as_mut().and_then(|(id, tarea)| Some((id.clone(), Tarea::recibir(tarea)?))) {
        let indice = params.presets.read().ok().and_then(|p| p.iter().position(|p| p.id == id));
        if let (Some(indice), false, Ok(mut niveles)) = (indice, gui.recalibrar.contains_key(&id), params.compensaciones.write()) {
            if let Some(n) = niveles.get_mut(indice) {
                *n = nivel;
            }
        }
        if gui.recalibrar.is_empty() {
            fijar_calibracion(params, crate::presets::VERSION_CALIBRACION);
        }
        estado.ediciones.fetch_add(1, Ordering::Release);
    }
    if gui.calibrando.as_ref().is_some_and(|(_, tarea)| tarea.is_some()) {
        return;
    }
    gui.calibrando = None;
    let ahora = Instant::now();
    let Some(id) = gui.recalibrar.iter().find(|(_, momento)| ahora >= **momento).map(|(id, _)| id.clone()) else { return };
    gui.recalibrar.remove(&id);
    let Some(preset) = params.presets.read().ok().and_then(|p| p.iter().find(|p| p.id == id).cloned()) else { return };
    gui.calibrando = Some((id, Some(Tarea::lanzar(move || calibrar(&preset)))));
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
    gui.sin_guardar.remove(&preset.id);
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
    pedir_calibracion(params, gui, indice, Duration::ZERO);
    recalibrar_pendiente(params, estado, gui);
}

pub fn crear(params: Arc<MusaParams>, estado: Arc<Estado>) -> Option<Box<dyn Editor>> {
    let params_build = params.clone();
    let estado_build = estado.clone();
    let ventana = params.editor_state.clone();
    create_egui_editor(
        params.editor_state.clone(),
        EstadoGui::default(),
        move |ctx, gui| {
            lienzo::instalar_letras(ctx);
            ctx.set_visuals(egui::Visuals::light());
            gui.abrir(&params_build, &estado_build);
        },
        move |ctx, setter, gui| {
            if let Ok(actuales) = params.presets.read() {
                if *actuales != *gui.presets {
                    gui.presets = Arc::new(actuales.clone());
                }
            }
            let presets = gui.presets.clone();
            let vigente = usize::try_from(estado.vigente.load(Ordering::Relaxed)).ok().or_else(|| {
                let elegido = params.preset.value().max(0) as usize;
                (elegido < presets.len()).then_some(elegido)
            });
            solo_inicio(gui, &params, &estado, setter);
            solo_mantener(gui, &params);
            recalibrar_pendiente(&params, &estado, gui);
            gui.recibir_iconos(ctx);
            gui.oraculo.atender();
            oraculo::recibir_sonido(gui, &params, &estado, setter);
            estado.afinando.store(gui.panel == Panel::Afinador, Ordering::Relaxed);
            let mut dibujar = |ui: &mut Ui| escena::vista(ui, &presets, vigente, gui, &params, &estado, setter);
            if crate::solo::es_solo() {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, dibujar);
            } else {
                ResizableWindow::new("musa").min_size(Vec2::new(640.0, 440.0)).show(ctx, &ventana, &mut dibujar);
            }
        },
    )
}

#[cfg(test)]
mod pruebas_gui {
    use super::*;

    #[test]
    fn nuevo_no_procede_con_cambios_sin_guardar() {
        let mut gui = EstadoGui::default();
        assert_eq!(impedimento_para_nuevo(&gui), None);
        gui.sin_guardar.insert("a".into(), "Jungla".into());
        assert_eq!(impedimento_para_nuevo(&gui).unwrap(), "Guarda \"Jungla\" primero, o pulsa Recargar para descartarlo");
    }

    #[test]
    fn el_afinador_suaviza_y_olvida() {
        let mut lectura = Lectura::default();
        lectura.actualizar(Some(110.0));
        assert_eq!(lectura.nota, "A2");
        lectura.actualizar(Some(111.0));
        assert!(lectura.cents > 0.0 && lectura.cents < 10.0);
        lectura.actualizar(None);
        assert_eq!(lectura.nota, "A2");
        lectura.vista = Instant::now().checked_sub(Duration::from_secs(2));
        lectura.actualizar(None);
        assert!(lectura.nota.is_empty() && lectura.vista.is_none());
    }

    #[test]
    fn al_recargar_sigue_el_mismo_preset() {
        let lista: Vec<Preset> = ["a", "c"].map(|id| musa_catalogo::preset_nuevo(id.into(), id.into(), "2026".into())).into();
        assert_eq!(reencontrar(&lista, Some("c"), 2), Some(1));
        assert_eq!(reencontrar(&lista, Some("b"), 1), Some(1));
        assert_eq!(reencontrar(&lista, Some("z"), 9), Some(1));
        assert_eq!(reencontrar(&[], Some("a"), 0), None);
    }

    #[test]
    fn calibra_todos_los_presets_editados() {
        let params = MusaParams::default();
        *params.presets.write().unwrap() = ["a", "b"].map(|id| musa_catalogo::preset_nuevo(id.into(), id.into(), "2026".into())).into();
        *params.compensaciones.write().unwrap() = vec![99.0, 99.0];
        let (estado, mut gui) = (Estado::default(), EstadoGui::default());
        pedir_calibracion(&params, &mut gui, 0, Duration::ZERO);
        pedir_calibracion(&params, &mut gui, 1, Duration::ZERO);
        assert_eq!(*params.calibracion.read().unwrap(), 0);
        for _ in 0..400 {
            recalibrar_pendiente(&params, &estado, &mut gui);
            std::thread::sleep(Duration::from_millis(10));
            if params.compensaciones.read().unwrap().iter().all(|c| *c != 99.0) {
                assert_eq!(*params.calibracion.read().unwrap(), crate::presets::VERSION_CALIBRACION);
                return;
            }
        }
        panic!("quedó un preset sin calibrar");
    }
}
