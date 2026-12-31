use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, FromSample, Host, SampleFormat, SizedSample, Stream, StreamConfig, SupportedStreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::params::MusaParams;
use crate::solo::Dispositivo;
use crate::vigia::{faltante, Informe, Pizarra, INQUIETO, LATIDO, TRANQUILO};
use crate::{Estado, Procesador};

const COLA: usize = 1 << 15;
const BLOQUE: usize = 1024;
const CUADROS: usize = 1 << 14;
const FUNDIDO: f32 = 1.0 / 256.0;
const CALLADO: Duration = Duration::from_secs(2);
const SILENCIO_S: f32 = 3.0;
const MARGEN_S: f64 = 0.002;
const EXCESO_S: f64 = 0.020;
const AJUSTE_MAXIMO: f64 = 0.002;

fn curva(v: &[[f32; 2]; 4], canal: usize, t: f32) -> f32 {
    let [a, b, c, d] = [v[0][canal], v[1][canal], v[2][canal], v[3][canal]];
    let recta = 0.5 * (c - a);
    let dos = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let tres = 0.5 * (d - a) + 1.5 * (b - c);
    ((tres * t + dos) * t + recta) * t + b
}

struct Lector {
    cola: Consumer<[f32; 2]>,
    bloque: Arc<AtomicU32>,
    fs_entrada: f64,
    fs_salida: f64,
    ajuste: f64,
    fase: f64,
    vecinas: [[f32; 2]; 4],
    margen: f64,
    minimo: f64,
    contadas: usize,
    listo: bool,
    volumen: f32,
}

impl Lector {
    fn nuevo(cola: Consumer<[f32; 2]>, bloque: Arc<AtomicU32>, fs_entrada: f64, fs_salida: f64) -> Self {
        Self {
            cola,
            bloque,
            fs_entrada,
            fs_salida,
            ajuste: 0.0,
            fase: 0.0,
            vecinas: [[0.0; 2]; 4],
            margen: fs_entrada * MARGEN_S,
            minimo: f64::INFINITY,
            contadas: 0,
            listo: false,
            volumen: 0.0,
        }
    }

    fn descartar(&mut self, cuantas: usize) {
        for _ in 0..cuantas {
            let _ = self.cola.pop();
        }
    }

    fn reserva(&self) -> f64 {
        f64::from(self.bloque.load(Ordering::Relaxed)) + self.fs_entrada * MARGEN_S
    }

    fn vaciado(&mut self, faltan: f64) {
        self.margen = (self.margen + faltan + self.fs_entrada * MARGEN_S).min(self.reserva());
        self.minimo = f64::INFINITY;
        self.contadas = 0;
        self.ajuste = 0.0;
        self.listo = false;
    }

    fn corregir(&mut self) {
        let error = self.minimo - self.margen;
        self.minimo = f64::INFINITY;
        self.contadas = 0;
        self.ajuste = 0.0;
        if error > self.fs_entrada * EXCESO_S {
            self.listo = false;
        } else if error.abs() > self.fs_entrada * MARGEN_S * 0.5 {
            self.ajuste = (error / (2.0 * self.fs_entrada)).clamp(-AJUSTE_MAXIMO, AJUSTE_MAXIMO);
        }
    }

    fn leer(&mut self, izq: &mut [f32], der: &mut [f32]) {
        if izq.is_empty() {
            return;
        }
        let paso = self.fs_entrada / self.fs_salida * (1.0 + self.ajuste);
        let necesita = (self.fase + paso * (izq.len() - 1) as f64).floor();
        let sobra = self.cola.slots() as f64 - necesita;
        let reserva = self.reserva();
        if !self.listo && self.volumen == 0.0 && sobra >= reserva {
            self.descartar((sobra - reserva) as usize);
            self.vecinas = [[0.0; 2]; 4];
            self.listo = true;
        } else if self.listo && sobra < 0.0 {
            self.vaciado(-sobra);
        }
        if !self.listo {
            for (i, d) in izq.iter_mut().zip(der.iter_mut()) {
                self.volumen = (self.volumen - FUNDIDO).max(0.0);
                *i = curva(&self.vecinas, 0, self.fase as f32) * self.volumen;
                *d = curva(&self.vecinas, 1, self.fase as f32) * self.volumen;
            }
            return;
        }
        self.minimo = self.minimo.min(self.cola.slots() as f64 - necesita);
        for (i, d) in izq.iter_mut().zip(der.iter_mut()) {
            while self.fase >= 1.0 {
                self.vecinas.rotate_left(1);
                self.vecinas[3] = self.cola.pop().unwrap_or(self.vecinas[2]);
                self.fase -= 1.0;
            }
            self.volumen = (self.volumen + FUNDIDO).min(1.0);
            *i = curva(&self.vecinas, 0, self.fase as f32) * self.volumen;
            *d = curva(&self.vecinas, 1, self.fase as f32) * self.volumen;
            self.fase += paso;
        }
        self.contadas += izq.len();
        if self.contadas as f64 >= self.fs_salida {
            self.corregir();
        }
    }

    fn retraso_ms(&self) -> f32 {
        (self.cola.slots() as f64 / self.fs_entrada * 1000.0) as f32
    }
}

fn afinar_hilo() {
    #[cfg(windows)]
    unsafe {
        let mut tarea = 0;
        windows_sys::Win32::System::Threading::AvSetMmThreadCharacteristicsW(windows_sys::core::w!("Pro Audio"), &mut tarea);
    }
}

#[allow(deprecated)]
fn sin_denormales() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        _mm_setcsr(_mm_getcsr() | 0x8040);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut fpcr: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr);
        std::arch::asm!("msr fpcr, {}", in(reg) fpcr | (1 << 24));
    }
}

fn dejar_entrar<T: SizedSample>(datos: &[T], canales: usize, cola: &mut Producer<[f32; 2]>) -> bool
where
    f32: FromSample<T>,
{
    let mut suena = false;
    for cuadro in datos.chunks_exact(canales) {
        let izq = f32::from_sample_(cuadro[0]);
        let der = cuadro.get(1).map_or(izq, |m| f32::from_sample_(*m));
        suena |= izq != 0.0 || der != 0.0;
        let _ = cola.push([izq, der]);
    }
    suena
}

fn dejar_salir<T: SizedSample + FromSample<f32>>(cuadros: &mut [T], canales: usize, izq: &[f32], der: &[f32]) {
    for ((cuadro, i), d) in cuadros.chunks_exact_mut(canales).zip(izq).zip(der) {
        if let [unico] = cuadro {
            *unico = T::from_sample_((i + d) * 0.5);
            continue;
        }
        cuadro.fill(T::EQUILIBRIUM);
        cuadro[0] = T::from_sample_(*i);
        cuadro[1] = T::from_sample_(*d);
    }
}

#[derive(Default)]
struct Senales {
    fallo: AtomicBool,
    vueltas_entrada: AtomicU32,
    vueltas_salida: AtomicU32,
    espera_entrada: AtomicU32,
    silencio: AtomicU32,
    bloque: Arc<AtomicU32>,
    retraso: AtomicU32,
}

struct Audio {
    _entrada: Option<Stream>,
    _salida: Stream,
    senales: Arc<Senales>,
    eleccion: (Option<String>, String),
    vistas: [(u32, Instant); 2],
}

impl Audio {
    fn en_silencio(&self) -> bool {
        f32::from_bits(self.senales.silencio.load(Ordering::Relaxed)) >= SILENCIO_S
    }

    fn detenido(&mut self) -> bool {
        let entrada = self._entrada.is_some().then_some(&self.senales.vueltas_entrada);
        let vueltas = [entrada, Some(&self.senales.vueltas_salida)];
        let mut detenido = self.senales.fallo.load(Ordering::Acquire);
        for (vista, vuelta) in self.vistas.iter_mut().zip(vueltas) {
            let Some(ahora) = vuelta.map(|v| v.load(Ordering::Relaxed)) else { continue };
            if ahora != vista.0 {
                *vista = (ahora, Instant::now());
            }
            detenido |= vista.1.elapsed() > CALLADO;
        }
        detenido
    }
}

macro_rules! segun_formato {
    ($formato:expr, $tipo:ident => $abrir:expr) => {
        match $formato {
            SampleFormat::F32 => { type $tipo = f32; $abrir }
            SampleFormat::I16 => { type $tipo = i16; $abrir }
            SampleFormat::I32 => { type $tipo = i32; $abrir }
            SampleFormat::U16 => { type $tipo = u16; $abrir }
            _ => return None,
        }
    };
}

fn flujo(config: &SupportedStreamConfig) -> StreamConfig {
    let mut flujo = config.config();
    flujo.buffer_size = if cfg!(windows) { BufferSize::Default } else { BufferSize::Fixed(256) };
    flujo
}

fn configs_entrada(aparato: &Device, fs: cpal::SampleRate) -> Vec<SupportedStreamConfig> {
    let Ok(base) = aparato.default_input_config() else { return Vec::new() };
    if base.sample_rate() == fs {
        return vec![base];
    }
    let misma = aparato.supported_input_configs().ok().and_then(|mut lista| {
        lista.find(|c| {
            c.channels() == base.channels()
                && c.sample_format() == base.sample_format()
                && (c.min_sample_rate()..=c.max_sample_rate()).contains(&fs)
        })
    });
    misma.map(|c| c.with_sample_rate(fs)).into_iter().chain([base]).collect()
}

fn abrir_entrada(aparato: &Device, config: &SupportedStreamConfig, fs: cpal::SampleRate, senales: &Arc<Senales>) -> Option<(Stream, Lector)> {
    let (mut productor, consumidor) = RingBuffer::new(COLA);
    let lector = Lector::nuevo(consumidor, senales.bloque.clone(), f64::from(config.sample_rate().0), f64::from(fs.0));
    let canales = usize::from(config.channels()).max(1);
    let fs_entrada = config.sample_rate().0 as f32;
    let (medidas, fallas) = (senales.clone(), senales.clone());
    let mut afinado = false;
    let mut silencio = 0.0;
    let flujo = flujo(config);
    let stream = segun_formato!(config.sample_format(), T => aparato.build_input_stream(
        &flujo,
        move |datos: &[T], info: &cpal::InputCallbackInfo| {
            if !std::mem::replace(&mut afinado, true) {
                afinar_hilo();
            }
            let marca = info.timestamp();
            let espera = marca.callback.duration_since(&marca.capture).unwrap_or_default().as_secs_f32();
            let bloque = (datos.len() / canales) as f32 / fs_entrada;
            medidas.espera_entrada.store(((espera - bloque).max(0.0) * 1000.0).to_bits(), Ordering::Relaxed);
            medidas.vueltas_entrada.fetch_add(1, Ordering::Relaxed);
            medidas.bloque.fetch_max((datos.len() / canales) as u32, Ordering::Relaxed);
            silencio = if dejar_entrar(datos, canales, &mut productor) { 0.0 } else { silencio + bloque };
            medidas.silencio.store(silencio.to_bits(), Ordering::Relaxed);
        },
        move |_| fallas.fallo.store(true, Ordering::Release),
        None,
    ))
    .ok()?;
    stream.play().ok()?;
    Some((stream, lector))
}

fn abrir_salida(aparato: &Device, config: &SupportedStreamConfig, mut lector: Option<Lector>, mut procesador: Procesador, senales: &Arc<Senales>) -> Option<Stream> {
    let canales = usize::from(config.channels()).max(1);
    let (medidas, fallas) = (senales.clone(), senales.clone());
    let (mut izq, mut der) = (vec![0.0f32; CUADROS], vec![0.0f32; CUADROS]);
    let mut afinado = false;
    let flujo = flujo(config);
    let stream = segun_formato!(config.sample_format(), T => aparato.build_output_stream(
        &flujo,
        move |datos: &mut [T], info: &cpal::OutputCallbackInfo| {
            if !std::mem::replace(&mut afinado, true) {
                afinar_hilo();
            }
            sin_denormales();
            medidas.vueltas_salida.fetch_add(1, Ordering::Relaxed);
            let marca = info.timestamp();
            let espera = marca.playback.duration_since(&marca.callback).unwrap_or_default().as_secs_f32() * 1000.0;
            let guardado = lector.as_ref().map_or(0.0, Lector::retraso_ms);
            let entrada = f32::from_bits(medidas.espera_entrada.load(Ordering::Relaxed));
            medidas.retraso.store((espera + guardado + entrada).to_bits(), Ordering::Relaxed);
            for trozo in datos.chunks_mut(CUADROS * canales) {
                let n = trozo.len() / canales;
                let (izq, der) = (&mut izq[..n], &mut der[..n]);
                match &mut lector {
                    Some(lector) => lector.leer(izq, der),
                    None => {
                        izq.fill(0.0);
                        der.fill(0.0);
                    }
                }
                for (izq, der) in izq.chunks_mut(BLOQUE).zip(der.chunks_mut(BLOQUE)) {
                    procesador.procesar(izq, der);
                }
                dejar_salir(trozo, canales, izq, der);
            }
        },
        move |_| fallas.fallo.store(true, Ordering::Release),
        None,
    ))
    .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn aparatos(host: &Host, captura: bool) -> Vec<(String, Device)> {
    let Ok(todos) = host.devices() else { return Vec::new() };
    let mut lista: Vec<(String, Device)> = Vec::new();
    for aparato in todos {
        let sirve = if captura { aparato.default_input_config().is_ok() } else { aparato.default_output_config().is_ok() };
        let Ok(nombre) = aparato.name() else { continue };
        if sirve && !lista.iter().any(|(n, _)| *n == nombre) {
            lista.push((nombre, aparato));
        }
    }
    lista
}

fn para_mostrar(lista: &[(String, Device)]) -> Vec<Dispositivo> {
    lista.iter().map(|(n, _)| Dispositivo { nodo: n.clone(), nombre: n.clone(), puertos: Vec::new() }).collect()
}

pub fn salida_del_sistema() -> Option<String> {
    a_salvo(|| cpal::default_host().default_output_device()?.name().ok())
}

fn abrir(entradas: &[(String, Device)], salidas: &[(String, Device)], eleccion: (Option<String>, String), params: &Arc<MusaParams>, estado: &Arc<Estado>) -> Option<(Audio, bool)> {
    let salida = &salidas.iter().find(|(n, _)| *n == eleccion.1)?.1;
    let config = salida.default_output_config().ok()?;
    let senales = Arc::new(Senales::default());
    let aparato = eleccion.0.as_ref().and_then(|e| entradas.iter().find(|(n, _)| n == e));
    let (entrada, lector) = aparato
        .and_then(|(_, a)| configs_entrada(a, config.sample_rate()).iter().find_map(|c| abrir_entrada(a, c, config.sample_rate(), &senales)))
        .unzip();
    let conectada = entrada.is_some() || aparato.is_none();
    let mut procesador = Procesador::nuevo(params.clone(), estado.clone());
    procesador.preparar(config.sample_rate().0 as f32, BLOQUE);
    let stream = abrir_salida(salida, &config, lector, procesador, &senales)?;
    Some((Audio { _entrada: entrada, _salida: stream, senales, eleccion, vistas: [(0, Instant::now()); 2] }, conectada))
}

fn a_salvo<T>(tarea: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(tarea)).ok().flatten()
}

pub(crate) fn vigilar(pizarra: Weak<Mutex<Pizarra>>, params: Arc<MusaParams>, estado: Arc<Estado>) {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32);
    }
    let host = cpal::default_host();
    let mut audio: Option<Audio> = None;
    let mut ultima: Option<(Instant, bool)> = None;
    let mut conectada = true;
    let mut en_silencio = false;
    loop {
        let Some(viva) = pizarra.upgrade() else { return };
        let fallo = audio.as_mut().is_some_and(Audio::detenido);
        let callada = audio.as_ref().is_some_and(Audio::en_silencio);
        let cambio = std::mem::replace(&mut en_silencio, callada) != callada;
        let toca = {
            let Ok(mut p) = viva.lock() else { return };
            let vencida = ultima.is_none_or(|(t, sano)| t.elapsed() > if sano { TRANQUILO } else { INQUIETO });
            (std::mem::take(&mut p.urgente) || fallo || cambio || vencida).then(|| (p.entrada.clone(), p.salida.clone()))
        };
        if let Some((entrada, salida)) = toca {
            let Some((entradas, salidas)) = a_salvo(|| Some((aparatos(&host, true), aparatos(&host, false)))) else {
                ultima = Some((Instant::now(), false));
                continue;
            };
            let esta = |lista: &[(String, Device)], n: &String| lista.iter().any(|(x, _)| x == n);
            let sin_entrada = entrada.as_ref().is_some_and(|e| !esta(&entradas, e));
            let sin_salida = salida.as_ref().is_some_and(|s| !esta(&salidas, s));
            let quiero = salida.or_else(salida_del_sistema).filter(|s| esta(&salidas, s)).map(|s| (entrada.clone().filter(|_| !sin_entrada), s));
            if fallo || !conectada || audio.as_ref().map(|a| &a.eleccion) != quiero.as_ref() {
                audio = None;
                conectada = true;
                if let Some((nuevo, bien)) = quiero.and_then(|q| a_salvo(|| abrir(&entradas, &salidas, q, &params, &estado))) {
                    audio = Some(nuevo);
                    conectada = bien;
                }
            }
            let aviso = faltante(sin_entrada, sin_salida)
                .or((audio.is_none()).then_some("No pude abrir la salida"))
                .or((!conectada).then_some(if cfg!(windows) { "No pude abrir la entrada, revisa el permiso del micrófono" } else { "No pude abrir la entrada" }))
                .or(entrada.is_none().then_some("Elige la entrada de tu guitarra"))
                .or(audio.as_ref().is_some_and(Audio::en_silencio).then_some(if cfg!(windows) { "No llega sonido, revisa el micrófono en Windows" } else { "No llega sonido de la entrada" }));
            ultima = Some((Instant::now(), aviso.is_none() || (audio.is_some() && !sin_entrada && !sin_salida)));
            if let Ok(mut p) = viva.lock() {
                p.informe = Informe { entradas: para_mostrar(&entradas), salidas: para_mostrar(&salidas), aviso: aviso.map(String::from), retraso_ms: None };
            }
        }
        if let (Some(a), Ok(mut p)) = (&audio, viva.lock()) {
            let retraso = f32::from_bits(a.senales.retraso.load(Ordering::Relaxed));
            p.informe.retraso_ms = (a.eleccion.0.is_some() && conectada).then_some(retraso);
        }
        drop(viva);
        thread::sleep(LATIDO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 48_000.0;

    fn seno(k: usize, fs: f64) -> f32 {
        (std::f64::consts::TAU * 440.0 * k as f64 / fs).sin() as f32
    }

    struct Corrida {
        audio: Vec<f32>,
        vacios: Vec<usize>,
        sobrante: f64,
    }

    fn correr(fs_entrada: f64, reloj: f64, bloque_e: usize, bloque_s: usize, temblor: f64, segundos: usize) -> Corrida {
        let (mut productor, consumidor) = RingBuffer::new(COLA);
        let mut lector = Lector::nuevo(consumidor, Arc::new(AtomicU32::new(bloque_e as u32)), fs_entrada, FS);
        let (mut metidas, mut audio, mut vacios) = (0usize, Vec::new(), Vec::new());
        let (mut izq, mut der) = (vec![0.0; bloque_s], vec![0.0; bloque_s]);
        let (mut antes, mut azar) = (false, 7u32);
        while audio.len() < segundos * FS as usize {
            azar = azar.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let tarde = temblor * f64::from(azar >> 16) / 65_536.0;
            let ahora = ((audio.len() + bloque_s) as f64 / FS + 0.003 - tarde) * fs_entrada * reloj;
            while (metidas + bloque_e) as f64 <= ahora {
                for _ in 0..bloque_e {
                    let m = seno(metidas, fs_entrada);
                    let _ = productor.push([m, -m]);
                    metidas += 1;
                }
            }
            lector.leer(&mut izq, &mut der);
            assert!(izq.iter().zip(&der).all(|(i, d)| (i + d).abs() < 1e-6));
            if antes && !lector.listo {
                vacios.push(audio.len());
            }
            antes = lector.listo;
            audio.extend_from_slice(&izq);
        }
        Corrida { audio, vacios, sobrante: lector.cola.slots() as f64 / fs_entrada }
    }

    fn salto_maximo(audio: &[f32]) -> f32 {
        audio.windows(2).map(|v| (v[1] - v[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn con_el_mismo_reloj_no_truena_y_queda_con_poco_retraso() {
        for (bloque, temblor) in [(480, 0.0), (480, 0.001), (256, 0.001)] {
            let c = correr(FS, 1.0, bloque, bloque, temblor, 40);
            assert!(c.vacios.is_empty(), "{bloque}: {:?}", c.vacios);
            assert!(c.sobrante < 0.005, "{bloque}: {}", c.sobrante);
            assert!(salto_maximo(&c.audio[FS as usize..]) < 0.06);
        }
    }

    #[test]
    fn sin_ajuste_la_senal_pasa_identica() {
        let (mut productor, consumidor) = RingBuffer::new(COLA);
        let mut lector = Lector::nuevo(consumidor, Arc::default(), FS, FS);
        (0..4_800).for_each(|k| productor.push([seno(k, FS); 2]).unwrap());
        let (mut izq, mut der) = ([0.0; 480], [0.0; 480]);
        lector.listo = true;
        lector.volumen = 1.0;
        lector.leer(&mut izq, &mut der);
        (3..480).for_each(|i| assert_eq!(izq[i], seno(i - 3, FS)));
    }

    #[test]
    fn dos_relojes_distintos_aprenden_y_dejan_de_tronar() {
        for reloj in [0.9997, 0.9999, 1.0001, 1.0003] {
            for (e, s) in [(480, 480), (448, 1056), (1056, 441), (128, 480), (480, 1920)] {
                let c = correr(FS, reloj, e, s, 0.001, 240);
                assert!(c.vacios.len() <= 2, "{reloj} {e} {s}: {:?}", c.vacios);
                assert!(c.sobrante < 0.06, "{reloj} {e} {s}: {}", c.sobrante);
                assert!(salto_maximo(&c.audio) < 0.07, "{reloj} {e} {s}");
                assert!(c.audio[c.audio.len() - FS as usize..].iter().any(|m| *m > 0.99), "{reloj} {e} {s}: mudo");
            }
        }
    }

    #[test]
    fn convierte_otra_frecuencia_sin_desafinar() {
        for fs in [44_100.0, 96_000.0] {
            let c = correr(fs, 1.0, 480, 480, 0.0, 40);
            let cola = &c.audio[c.audio.len() - FS as usize * 4..];
            let cruces = cola.windows(2).filter(|v| v[0] <= 0.0 && v[1] > 0.0).count() as f64 / 4.0;
            assert!((cruces - 440.0).abs() < 1.0, "{fs}: {cruces}");
            assert!(salto_maximo(cola) < 0.06, "{fs}");
        }
    }

    #[test]
    fn se_recupera_si_la_entrada_se_detiene() {
        let (mut productor, consumidor) = RingBuffer::new(COLA);
        let mut lector = Lector::nuevo(consumidor, Arc::new(AtomicU32::new(256)), FS, FS);
        let (mut izq, mut der) = ([0.0; 256], [0.0; 256]);
        for _ in 0..50 {
            lector.leer(&mut izq, &mut der);
        }
        assert!(izq.iter().all(|m| *m == 0.0));
        for _ in 0..400 {
            (0..256).for_each(|_| productor.push([0.5; 2]).unwrap());
            lector.leer(&mut izq, &mut der);
        }
        assert_eq!(izq[255], 0.5);
    }

    #[test]
    fn acomoda_los_canales_de_cada_interfaz() {
        let (mut productor, mut consumidor) = RingBuffer::new(8);
        assert!(dejar_entrar(&[16_384i16, -16_384], 1, &mut productor));
        assert_eq!(consumidor.pop(), Ok([0.5, 0.5]));
        assert_eq!(consumidor.pop(), Ok([-0.5, -0.5]));
        assert!(dejar_entrar(&[0.1f32, 0.2, 0.9, 0.9], 4, &mut productor));
        assert_eq!(consumidor.pop(), Ok([0.1, 0.2]));
        assert!(!dejar_entrar(&[0i16; 4], 2, &mut productor));
        assert!(dejar_entrar(&[0i16, 0, 0, 1], 2, &mut productor));
        let mut mono = [0.0f32; 1];
        dejar_salir(&mut mono, 1, &[0.2], &[0.4]);
        assert!((mono[0] - 0.3).abs() < 1e-6);
        let mut cuatro = [9.0f32; 4];
        dejar_salir(&mut cuatro, 4, &[0.2], &[0.4]);
        assert_eq!(cuatro, [0.2, 0.4, 0.0, 0.0]);
    }
}
