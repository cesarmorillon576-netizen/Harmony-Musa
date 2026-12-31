use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::process::Command;
use std::thread;
use std::time::Instant;

use jack::{AsyncClient, AudioIn, AudioOut, Client, ClientOptions, ClientStatus, Control, Frames, NotificationHandler, Port, ProcessHandler, ProcessScope};

use crate::motor::{faltante, sin_denormales, BLOQUE, INQUIETO, LATIDO, SILENCIO_S, TRANQUILO};
use crate::params::MusaParams;
use crate::solo::{desconectar_dispositivo, dispositivos, enlazar, limpiar_salida, CLIENTE};
use crate::vigia::{Informe, Pizarra};
use crate::{Estado, Procesador};

#[derive(Default)]
struct Senales {
    caido: AtomicBool,
    silencio: AtomicU32,
}

struct Avisos {
    senales: Arc<Senales>,
    frecuencia: Frames,
}

impl NotificationHandler for Avisos {
    fn shutdown(&mut self, _: ClientStatus, _: &str) {
        self.senales.caido.store(true, Ordering::Release);
    }

    fn sample_rate(&mut self, _: &Client, frecuencia: Frames) -> Control {
        if frecuencia != self.frecuencia {
            self.senales.caido.store(true, Ordering::Release);
        }
        Control::Continue
    }
}

struct Audio {
    entradas: [Port<AudioIn>; 2],
    salidas: [Port<AudioOut>; 2],
    procesador: Procesador,
    senales: Arc<Senales>,
    frecuencia: f32,
    bloque: Frames,
    silencio: f32,
}

impl ProcessHandler for Audio {
    fn process(&mut self, _: &Client, ps: &ProcessScope) -> Control {
        if self.bloque == 0 {
            self.bloque = ps.n_frames();
        }
        if self.bloque != ps.n_frames() {
            self.senales.caido.store(true, Ordering::Release);
        }
        if self.senales.caido.load(Ordering::Acquire) {
            return Control::Continue;
        }
        sin_denormales();
        let [izq, der] = &mut self.salidas;
        let (izq, der) = (izq.as_mut_slice(ps), der.as_mut_slice(ps));
        izq.copy_from_slice(self.entradas[0].as_slice(ps));
        der.copy_from_slice(self.entradas[1].as_slice(ps));
        let suena = izq.iter().chain(der.iter()).any(|x| *x != 0.0);
        self.silencio = if suena { 0.0 } else { self.silencio + izq.len() as f32 / self.frecuencia };
        self.senales.silencio.store(self.silencio.to_bits(), Ordering::Relaxed);
        self.procesador.procesar(izq, der);
        Control::Continue
    }
}

struct Vivo {
    _cliente: AsyncClient<Avisos, Audio>,
    senales: Arc<Senales>,
}

struct Servidor {
    params: Arc<MusaParams>,
    estado: Arc<Estado>,
    vivo: Option<Vivo>,
}

impl Servidor {
    fn caido(&self) -> bool {
        self.vivo.as_ref().is_some_and(|v| v.senales.caido.load(Ordering::Acquire))
    }

    fn en_silencio(&self) -> bool {
        self.vivo.as_ref().is_some_and(|v| f32::from_bits(v.senales.silencio.load(Ordering::Relaxed)) >= SILENCIO_S)
    }

    fn asegurar(&mut self) -> bool {
        if self.caido() {
            self.vivo = None;
        }
        if self.vivo.is_none() {
            self.vivo = self.abrir().ok();
        }
        self.vivo.is_some()
    }

    fn abrir(&self) -> Result<Vivo, jack::Error> {
        let (cliente, _) = Client::new(CLIENTE, ClientOptions::NO_START_SERVER)?;
        let frecuencia = cliente.sample_rate() as Frames;
        let mut procesador = Procesador::nuevo(self.params.clone(), self.estado.clone());
        procesador.preparar(frecuencia as f32, BLOQUE);
        let senales = Arc::new(Senales::default());
        let audio = Audio {
            entradas: [cliente.register_port("input_1", AudioIn)?, cliente.register_port("input_2", AudioIn)?],
            salidas: [cliente.register_port("output_1", AudioOut)?, cliente.register_port("output_2", AudioOut)?],
            procesador,
            senales: senales.clone(),
            frecuencia: frecuencia as f32,
            bloque: 0,
            silencio: 0.0,
        };
        let avisos = Avisos { senales: senales.clone(), frecuencia };
        let cliente = cliente.activate_async(avisos, audio)?;
        priorizar();
        Ok(Vivo { _cliente: cliente, senales })
    }
}

fn sin_prioridad(stat: &str) -> bool {
    stat.rsplit_once(')').and_then(|(_, campos)| campos.split_whitespace().nth(37)) == Some("0")
}

fn priorizar() {
    let Ok(hilos) = std::fs::read_dir("/proc/self/task") else { return };
    for hilo in hilos.flatten() {
        let leer = |archivo| std::fs::read_to_string(hilo.path().join(archivo)).unwrap_or_default();
        if !leer("comm").contains("data-loop") || !sin_prioridad(&leer("stat")) {
            continue;
        }
        let (proceso, hilo) = (std::process::id().to_string(), hilo.file_name());
        let resultado = Command::new("busctl")
            .args(["--system", "--timeout=2", "call", "org.freedesktop.RealtimeKit1", "/org/freedesktop/RealtimeKit1"])
            .args(["org.freedesktop.RealtimeKit1", "MakeThreadRealtimeWithPID", "ttu", &proceso])
            .arg(hilo)
            .arg("20")
            .output();
        if !resultado.is_ok_and(|r| r.status.success()) {
            eprintln!("El audio corre sin prioridad, puede haber cortes");
        }
    }
}

fn pendiente(entrada: bool, salida: bool, silencio: bool) -> Option<&'static str> {
    match (entrada, salida) {
        (false, _) => Some("Elige la entrada de tu guitarra"),
        (_, false) => Some("Elige por dónde quieres escuchar"),
        _ => silencio.then_some("No llega sonido de la entrada"),
    }
}

fn revisar(entrada: &Option<String>, salida: &Option<String>, servidor: &mut Servidor) -> (Informe, bool) {
    let (entradas, salidas) = (dispositivos(true), dispositivos(false));
    let abierto = servidor.asegurar();
    let mut aviso = None;
    let mut faltan = [false; 2];
    for (k, (nodo, lista)) in [(entrada, &entradas), (salida, &salidas)].into_iter().enumerate() {
        let Some(nodo) = nodo else { continue };
        let Some(d) = lista.iter().find(|d| d.nodo == *nodo) else {
            faltan[k] = true;
            continue;
        };
        let captura = k == 0;
        match enlazar(d, captura, true) {
            Ok(()) if !captura => limpiar_salida(d),
            Ok(()) => {}
            Err(e) => aviso = Some(format!("No pude conectar: {e}")),
        }
    }
    if let Some(texto) = faltante(faltan[0], faltan[1]) {
        aviso = Some(texto.to_string());
    }
    if !abierto || (entradas.is_empty() && salidas.is_empty()) {
        aviso = Some("PipeWire no disponible".to_string());
    }
    let sano = aviso.is_none();
    let aviso = aviso.or_else(|| pendiente(entrada.is_some(), salida.is_some(), servidor.en_silencio()).map(String::from));
    (Informe { entradas, salidas, aviso, retraso_ms: None }, sano)
}

pub fn vigilar(pizarra: Weak<Mutex<Pizarra>>, params: Arc<MusaParams>, estado: Arc<Estado>) {
    let mut servidor = Servidor { params, estado, vivo: None };
    let mut ultima: Option<(Instant, bool)> = None;
    let mut callaba = false;
    loop {
        let Some(viva) = pizarra.upgrade() else { return };
        let toca = {
            let Ok(mut p) = viva.lock() else { return };
            let vencida = ultima.is_none_or(|(t, sano)| t.elapsed() > if sano { TRANQUILO } else { INQUIETO });
            let cambio = std::mem::replace(&mut callaba, servidor.en_silencio()) != servidor.en_silencio();
            (std::mem::take(&mut p.urgente) || servidor.caido() || cambio || vencida).then(|| (p.entrada.clone(), p.salida.clone(), std::mem::take(&mut p.soltar)))
        };
        if let Some((entrada, salida, soltar)) = toca {
            soltar.iter().for_each(|(d, captura)| desconectar_dispositivo(d, *captura));
            let (informe, sano) = revisar(&entrada, &salida, &mut servidor);
            ultima = Some((Instant::now(), sano));
            if let Ok(mut p) = viva.lock() {
                p.informe = informe;
            }
        }
        drop(viva);
        thread::sleep(LATIDO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distingue_un_hilo_con_prioridad() {
        let stat = |prioridad: u32, politica: u32| format!("72089 (data loop) 0) S {} {prioridad} {politica} 0 0 0", ["1"; 36].join(" "));
        assert!(sin_prioridad(&stat(0, 0)));
        assert!(!sin_prioridad(&stat(20, 2)));
        assert!(!sin_prioridad(""));
    }
}
