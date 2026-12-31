use std::sync::atomic::Ordering;
use std::sync::mpsc::sync_channel;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, S_OK, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};

use crate::motor::{a_f32, Emisor, Formato, Receptor, Senales, ARRANQUE_S};

const BLOQUE_MINIMO: u32 = 128;
const COLA_MINIMA_S: f32 = 0.004;
const PERIODO_RAPIDO_S: f32 = 0.005;
const EXCLUSIVO_MINIMO: i64 = 30_000;
const SEGUNDO: f64 = 10_000_000.0;

pub struct Flujo {
    parar: HANDLE,
    hilo: Option<JoinHandle<()>>,
}

impl Drop for Flujo {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.parar);
            if let Some(hilo) = self.hilo.take() {
                let _ = hilo.join();
            }
            let _ = CloseHandle(self.parar);
        }
    }
}

struct Evento(HANDLE);

impl Drop for Evento {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Linea {
    cliente: IAudioClient,
    evento: Evento,
    formato: Formato,
    canales: usize,
    fs: f32,
    periodo: u32,
    bufer: u32,
    exclusiva: bool,
}

struct Mezcla(*mut WAVEFORMATEX);

impl Drop for Mezcla {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
    }
}

impl Mezcla {
    fn de(cliente: &IAudioClient, fs: u32) -> Option<(Self, Formato, usize)> {
        unsafe {
            let mezcla = Self(cliente.GetMixFormat().ok()?);
            let f = mezcla.0.read_unaligned();
            let subtipo = if u32::from(f.wFormatTag) == WAVE_FORMAT_EXTENSIBLE {
                (mezcla.0 as *const WAVEFORMATEXTENSIBLE).read_unaligned().SubFormat
            } else if u32::from(f.wFormatTag) == WAVE_FORMAT_IEEE_FLOAT {
                KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
            } else {
                KSDATAFORMAT_SUBTYPE_PCM
            };
            let flotante = subtipo == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && f.wBitsPerSample == 32;
            (flotante && f.nSamplesPerSec == fs).then_some((mezcla, Formato::F32, usize::from(f.nChannels)))
        }
    }
}

fn buscar(nombre: &str, flujo: EDataFlow) -> Option<IMMDevice> {
    unsafe {
        let todos: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let lista = todos.EnumAudioEndpoints(flujo, DEVICE_STATE_ACTIVE).ok()?;
        (0..lista.GetCount().ok()?).filter_map(|i| lista.Item(i).ok()).find(|d| {
            let valor = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName));
            valor.is_ok_and(|v| {
                let v = v.as_raw().Anonymous.Anonymous;
                v.vt == VT_LPWSTR.0 && PCWSTR(v.Anonymous.pwszVal).to_string().is_ok_and(|n| n == nombre)
            })
        })
    }
}

fn cerrar_trato(cliente: IAudioClient, formato: Formato, canales: usize, fs: u32, periodo: u32, exclusiva: bool) -> Option<Linea> {
    unsafe {
        let evento = Evento(CreateEventW(None, false, false, None).ok()?);
        cliente.SetEventHandle(evento.0).ok()?;
        let bufer = cliente.GetBufferSize().ok()?;
        let periodo = if exclusiva { bufer } else { periodo };
        Some(Linea { cliente, evento, formato, canales, fs: fs as f32, periodo, bufer, exclusiva })
    }
}

fn periodo_corto(cliente: &IAudioClient3, mezcla: &Mezcla) -> Option<u32> {
    let (mut normal, mut unidad, mut minimo, mut maximo) = (0, 0, 0, 0);
    unsafe { cliente.GetSharedModeEnginePeriod(mezcla.0, &mut normal, &mut unidad, &mut minimo, &mut maximo).ok()? };
    let unidad = unidad.max(1);
    Some((minimo.max(BLOQUE_MINIMO).div_ceil(unidad) * unidad).min(maximo))
}

fn compartida(aparato: &IMMDevice, fs: u32, solo_rapida: bool) -> Option<Linea> {
    unsafe {
        let rapida = || {
            let nuevo: IAudioClient3 = aparato.Activate(CLSCTX_ALL, None).ok()?;
            let cliente: IAudioClient = nuevo.cast().ok()?;
            let (mezcla, formato, canales) = Mezcla::de(&cliente, fs)?;
            let periodo = periodo_corto(&nuevo, &mezcla)?;
            if solo_rapida && periodo as f32 > fs as f32 * PERIODO_RAPIDO_S {
                return None;
            }
            nuevo.InitializeSharedAudioStream(AUDCLNT_STREAMFLAGS_EVENTCALLBACK, periodo, mezcla.0, None).ok()?;
            cerrar_trato(cliente, formato, canales, fs, periodo, false)
        };
        if let Some(linea) = rapida() {
            return Some(linea);
        }
        if solo_rapida {
            return None;
        }
        let cliente: IAudioClient = aparato.Activate(CLSCTX_ALL, None).ok()?;
        let (mezcla, formato, canales) = Mezcla::de(&cliente, fs)?;
        let mut normal = 0;
        cliente.GetDevicePeriod(Some(&mut normal), None).ok()?;
        cliente.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 0, 0, mezcla.0, None).ok()?;
        cerrar_trato(cliente, formato, canales, fs, (normal as f64 * f64::from(fs) / SEGUNDO).ceil() as u32, false)
    }
}

fn formato_pcm(canales: u16, bits: u16, utiles: u16, fs: u32, extendido: bool) -> WAVEFORMATEXTENSIBLE {
    let marco = canales * bits / 8;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: if extendido { WAVE_FORMAT_EXTENSIBLE as u16 } else { WAVE_FORMAT_PCM as u16 },
            nChannels: canales,
            nSamplesPerSec: fs,
            nAvgBytesPerSec: fs * u32::from(marco),
            nBlockAlign: marco,
            wBitsPerSample: bits,
            cbSize: if extendido { 22 } else { 0 },
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: utiles },
        dwChannelMask: if canales == 1 { 4 } else { 3 },
        SubFormat: if extendido { KSDATAFORMAT_SUBTYPE_PCM } else { GUID::zeroed() },
    }
}

fn exclusiva(aparato: &IMMDevice, fs: u32) -> Option<Linea> {
    let tipos = [(16, 16, true), (16, 16, false), (24, 24, true), (32, 24, true), (32, 32, true)];
    unsafe {
        for canales in [2u16, 1] {
            for (bits, utiles, extendido) in tipos {
                let onda = formato_pcm(canales, bits, utiles, fs, extendido);
                let onda = &raw const onda as *const WAVEFORMATEX;
                let cliente: IAudioClient = aparato.Activate(CLSCTX_ALL, None).ok()?;
                if cliente.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, onda, None) != S_OK {
                    continue;
                }
                let formato = match bits {
                    16 => Formato::I16,
                    24 => Formato::I24,
                    _ => Formato::I32,
                };
                let mut minimo = 0;
                cliente.GetDevicePeriod(None, Some(&mut minimo)).ok()?;
                let tiempo = minimo.max(EXCLUSIVO_MINIMO);
                let iniciar = |c: &IAudioClient, t| c.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, t, t, onda, None);
                let listo = match iniciar(&cliente, tiempo) {
                    Ok(()) => cliente,
                    Err(e) if e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
                        let cuadros = cliente.GetBufferSize().ok()?;
                        drop(cliente);
                        let otro: IAudioClient = aparato.Activate(CLSCTX_ALL, None).ok()?;
                        iniciar(&otro, (SEGUNDO * f64::from(cuadros) / f64::from(fs)).round() as i64).ok()?;
                        otro
                    }
                    Err(_) => return None,
                };
                return cerrar_trato(listo, formato, usize::from(canales), fs, 0, true);
            }
        }
        None
    }
}

fn esperar(parar: HANDLE, evento: &Evento) -> windows::core::Result<Option<bool>> {
    match unsafe { WaitForMultipleObjects(&[parar, evento.0], false, 500) } {
        WAIT_OBJECT_0 => Ok(None),
        WAIT_TIMEOUT => Ok(Some(false)),
        WAIT_FAILED => Err(windows::core::Error::from_win32()),
        _ => Ok(Some(true)),
    }
}

fn correr_entrada(l: &Linea, receptor: &mut Receptor, parar: HANDLE) -> windows::core::Result<()> {
    unsafe {
        let captura: IAudioCaptureClient = l.cliente.GetService()?;
        let mut hercios = 0;
        QueryPerformanceFrequency(&mut hercios)?;
        let mut muestras = Vec::with_capacity(l.bufer as usize * l.canales);
        l.cliente.Start()?;
        while let Some(hay) = esperar(parar, &l.evento)? {
            while hay && (l.exclusiva || captura.GetNextPacketSize()? > 0) {
                let (mut datos, mut cuadros, mut marcas, mut cuando) = (std::ptr::null_mut(), 0, 0, 0);
                match captura.GetBuffer(&mut datos, &mut cuadros, &mut marcas, None, Some(&mut cuando)) {
                    Err(e) if l.exclusiva && e.code() == AUDCLNT_E_BUFFER_ERROR => break,
                    otro => otro?,
                }
                if cuadros == 0 {
                    break;
                }
                let total = cuadros as usize * l.canales;
                if marcas & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    muestras.clear();
                    muestras.resize(total, 0.0);
                } else {
                    a_f32(std::slice::from_raw_parts(datos, total * l.formato.bytes()), l.formato, &mut muestras);
                }
                captura.ReleaseBuffer(cuadros)?;
                let mut ahora = 0;
                QueryPerformanceCounter(&mut ahora)?;
                let espera = ahora as f64 / hercios as f64 - cuando as f64 / SEGUNDO;
                receptor.tomar(&muestras, l.canales, espera.clamp(0.0, 1.0) as f32);
                if l.exclusiva {
                    break;
                }
            }
        }
        l.cliente.Stop()
    }
}

fn correr_salida(l: &Linea, emisor: &mut Emisor, parar: HANDLE) -> windows::core::Result<()> {
    unsafe {
        let salida: IAudioRenderClient = l.cliente.GetService()?;
        let mut objetivo = (((l.fs * COLA_MINIMA_S) as u32).div_ceil(l.periodo) * l.periodo).min(l.bufer);
        salida.GetBuffer(objetivo)?;
        salida.ReleaseBuffer(objetivo, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
        l.cliente.Start()?;
        let inicio = Instant::now();
        let mut ultima = inicio;
        while let Some(hay) = esperar(parar, &l.evento)? {
            if !hay {
                continue;
            }
            let pendiente = l.cliente.GetCurrentPadding()?;
            let tarde = ultima.elapsed().as_secs_f32() * l.fs > objetivo as f32 + l.periodo as f32 * 0.9;
            ultima = Instant::now();
            if tarde && pendiente == 0 && inicio.elapsed().as_secs_f64() > ARRANQUE_S {
                objetivo = (objetivo + l.periodo).min(l.bufer);
            }
            let faltan = objetivo.saturating_sub(pendiente);
            if faltan == 0 {
                continue;
            }
            let datos = salida.GetBuffer(faltan)? as *mut f32;
            let muestras = std::slice::from_raw_parts_mut(datos, faltan as usize * l.canales);
            emisor.llenar(muestras, l.canales, (pendiente + l.periodo) as f32 / l.fs);
            salida.ReleaseBuffer(faltan, 0)?;
        }
        l.cliente.Stop()
    }
}

fn lanzar<W: Send + 'static>(
    senales: Arc<Senales>,
    mut trabajo: W,
    preparar: impl FnOnce() -> Option<Linea> + Send + 'static,
    correr: fn(&Linea, &mut W, HANDLE) -> windows::core::Result<()>,
) -> Result<Flujo, Option<W>> {
    let Ok(parar) = (unsafe { CreateEventW(None, true, false, None) }) else { return Err(Some(trabajo)) };
    let (avisar, respuesta) = sync_channel(1);
    let hilo = thread::spawn(move || {
        let iniciado = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        match preparar() {
            None => drop(avisar.send(Err(Some(trabajo)))),
            Some(linea) => {
                let _ = avisar.send(Ok(()));
                if correr(&linea, &mut trabajo, parar).is_err() {
                    senales.fallo.store(true, Ordering::Release);
                }
            }
        }
        if iniciado {
            unsafe { CoUninitialize() };
        }
    });
    let flujo = Flujo { parar, hilo: Some(hilo) };
    respuesta.recv().unwrap_or(Err(None)).map(|()| flujo)
}

pub fn entrada(nombre: &str, fs: u32, receptor: Receptor, senales: &Arc<Senales>) -> Option<Flujo> {
    let nombre = nombre.to_string();
    let preparar = move || {
        let aparato = buscar(&nombre, eCapture)?;
        compartida(&aparato, fs, true).or_else(|| exclusiva(&aparato, fs)).or_else(|| compartida(&aparato, fs, false))
    };
    lanzar(senales.clone(), receptor, preparar, correr_entrada).ok()
}

pub fn salida(nombre: &str, fs: u32, emisor: Emisor, senales: &Arc<Senales>) -> Result<Flujo, Option<Emisor>> {
    let nombre = nombre.to_string();
    lanzar(senales.clone(), emisor, move || compartida(&buscar(&nombre, eRender)?, fs, false), correr_salida)
}
