use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

use dsp::Cadena;
use musa_catalogo::Gabinete;
use presets::Aplicador;

use nih_plug::prelude::*;

pub mod afinador;
mod ajustes;
pub mod dsp;
mod gui;
mod iconos;
mod idioma;
mod nuevo;
pub mod solo;
mod vigia;
#[cfg(feature = "standalone")]
mod motor;
#[cfg(all(target_os = "linux", feature = "standalone"))]
mod servidor;
#[cfg(feature = "standalone")]
pub mod ventana;
#[cfg(all(windows, feature = "standalone"))]
mod wasapi;
pub mod oraculo;
pub mod params;
pub mod presets;

use params::MusaParams;

pub struct Estado {
    pub frecuencia: AtomicF32,
    pub vigente: AtomicI32,
    pub recargas: AtomicU32,
    pub ediciones: AtomicU32,
    pub afinando: AtomicBool,
    pub silenciar: AtomicBool,
    pub escucha: Arc<afinador::Escucha>,
    pub pulsos: dsp::pulsos::Pulsos,
}

impl Default for Estado {
    fn default() -> Self {
        Self {
            frecuencia: AtomicF32::new(0.0),
            vigente: AtomicI32::new(-1),
            recargas: AtomicU32::new(0),
            ediciones: AtomicU32::new(0),
            afinando: AtomicBool::new(false),
            silenciar: AtomicBool::new(true),
            escucha: Arc::default(),
            pulsos: Default::default(),
        }
    }
}

pub fn recargar_presets(params: &MusaParams, manda_el_disco: bool) {
    nuevo::estrenar(&presets::dir_presets());
    let en_disco: Vec<_> = musa_catalogo::listar_presets(&presets::dir_presets())
        .into_iter()
        .map(|(_, p)| p)
        .collect();
    let (mut fusionados, mut previos) = match params.presets.read() {
        Ok(guardados) => (presets::reunir(&guardados, &en_disco, manda_el_disco), guardados.clone()),
        Err(_) => return,
    };
    for preset in fusionados.iter_mut().chain(&mut previos) {
        musa_catalogo::preparar_preset(preset);
    }
    let vigentes = params
        .calibracion
        .read()
        .is_ok_and(|v| *v == presets::VERSION_CALIBRACION);
    let compensaciones = match params.compensaciones.read() {
        Ok(actuales) if vigentes => presets::calibrar_todos(&fusionados, &previos, &actuales),
        Ok(_) => presets::calibrar_todos(&fusionados, &[], &[]),
        Err(_) => return,
    };
    if let (Ok(mut lista), Ok(mut niveles), Ok(mut version)) = (
        params.presets.write(),
        params.compensaciones.write(),
        params.calibracion.write(),
    ) {
        *lista = fusionados;
        *niveles = compensaciones;
        *version = presets::VERSION_CALIBRACION;
    }
}

pub struct Procesador {
    params: Arc<MusaParams>,
    estado: Arc<Estado>,
    cadena: Cadena,
    aplicador: Aplicador,
    recargas_vistas: u32,
    ediciones_vistas: u32,
}

impl Procesador {
    pub fn nuevo(params: Arc<MusaParams>, estado: Arc<Estado>) -> Self {
        Self {
            params,
            estado,
            cadena: Cadena::completa(),
            aplicador: Aplicador::default(),
            recargas_vistas: 0,
            ediciones_vistas: 0,
        }
    }

    pub fn preparar(&mut self, frecuencia: f32, max_bloque: usize) {
        self.estado.frecuencia.store(frecuencia, Ordering::Relaxed);
        self.cadena.fijar_entrada_db(self.params.entrada.value());
        self.cadena.fijar_salida_db(self.params.salida.value());
        self.cadena.preparar(frecuencia, max_bloque);
        self.aplicador.invalidar();
    }

    pub fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        let recargas = self.estado.recargas.load(Ordering::Acquire);
        if recargas != self.recargas_vistas {
            self.recargas_vistas = recargas;
            self.aplicador.invalidar();
        }
        let ediciones = self.estado.ediciones.load(Ordering::Acquire);
        if ediciones != self.ediciones_vistas {
            self.ediciones_vistas = ediciones;
            self.aplicador.invalidar();
        }
        self.cadena.fijar_entrada_db(self.params.entrada.value());
        self.cadena.fijar_salida_db(self.params.salida.value());
        if let (Ok(presets), Ok(compensaciones)) = (
            self.params.presets.try_read(),
            self.params.compensaciones.try_read(),
        ) {
            let indice = self.params.preset.value().max(0) as usize;
            self.aplicador.actualizar(
                &mut self.cadena,
                &presets,
                &compensaciones,
                indice,
                self.params.modos(),
            );
            let gabinete = self
                .aplicador
                .vigente()
                .and_then(|i| presets.get(i))
                .map_or(Gabinete::Guitarra, |p| p.gabinete);
            self.cadena.fijar_modelo(gabinete);
        }
        let vigente = self.aplicador.vigente().map_or(-1, |v| v as i32);
        self.estado.vigente.store(vigente, Ordering::Relaxed);

        let abierta = self.params.editor_state.is_open();
        let afinando = abierta && self.estado.afinando.load(Ordering::Relaxed);
        self.cadena.fijar_silencio(afinando && self.estado.silenciar.load(Ordering::Relaxed));
        self.cadena.procesar_con(izq, der, abierta.then_some(&*self.estado.escucha));
        if abierta {
            self.cadena.publicar(&self.estado.pulsos);
        }
    }
}

pub struct Musa {
    procesador: Procesador,
    entrada_mono: bool,
    motor_propio: bool,
}

impl Default for Musa {
    fn default() -> Self {
        Self {
            procesador: Procesador::nuevo(Arc::default(), Arc::default()),
            entrada_mono: false,
            motor_propio: cfg!(feature = "standalone") && solo::es_solo(),
        }
    }
}

impl Plugin for Musa {
    const NAME: &'static str = "Harmony Musa";
    const VENDOR: &'static str = "César";
    const URL: &'static str = "https://github.com/cmorillon/Harmony-Musa";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.procesador.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        gui::crear(self.procesador.params.clone(), self.procesador.estado.clone())
    }

    fn initialize(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.entrada_mono = audio_io_layout.main_input_channels == NonZeroU32::new(1);
        recargar_presets(&self.procesador.params, false);
        self.procesador.preparar(buffer_config.sample_rate, buffer_config.max_buffer_size as usize);
        true
    }

    fn reset(&mut self) {
        self.procesador.cadena.reiniciar();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if self.motor_propio {
            return ProcessStatus::KeepAlive;
        }
        let canales = buffer.as_slice();
        let (izq, resto) = canales.split_at_mut(1);
        let (izq, der) = (&mut *izq[0], &mut *resto[0]);
        if self.entrada_mono {
            der.copy_from_slice(izq);
        }
        self.procesador.procesar(izq, der);
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for Musa {
    const CLAP_ID: &'static str = "com.cesar.harmony-musa";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Pedalera multiefectos para guitarra y bajo");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::MultiEffects,
    ];
}

impl Vst3Plugin for Musa {
    const VST3_CLASS_ID: [u8; 16] = *b"HarmonyMusaPedal";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nih_export_clap!(Musa);
nih_export_vst3!(Musa);
