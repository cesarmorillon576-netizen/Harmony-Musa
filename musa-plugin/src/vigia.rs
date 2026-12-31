use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use crate::params::MusaParams;
use crate::Estado;
use crate::solo::{desconectar_dispositivo, dispositivos, enlazar, limpiar_salida, Dispositivo};

pub(crate) const LATIDO: Duration = Duration::from_millis(80);
pub(crate) const TRANQUILO: Duration = Duration::from_secs(3);
pub(crate) const INQUIETO: Duration = Duration::from_millis(700);

#[derive(Default, Clone)]
pub struct Informe {
    pub entradas: Vec<Dispositivo>,
    pub salidas: Vec<Dispositivo>,
    pub aviso: Option<String>,
    pub retraso_ms: Option<[f32; 3]>,
}

#[derive(Default)]
pub(crate) struct Pizarra {
    pub(crate) entrada: Option<String>,
    pub(crate) salida: Option<String>,
    soltar: Vec<(Dispositivo, bool)>,
    pub(crate) urgente: bool,
    pub(crate) informe: Informe,
}

pub struct Vigia {
    pizarra: Arc<Mutex<Pizarra>>,
}

impl Vigia {
    pub fn nuevo(entrada: Option<String>, salida: Option<String>, _params: &Arc<MusaParams>, _estado: &Arc<Estado>) -> Self {
        let pizarra = Arc::new(Mutex::new(Pizarra {
            entrada,
            salida,
            urgente: true,
            ..Pizarra::default()
        }));
        let debil = Arc::downgrade(&pizarra);
        #[cfg(feature = "standalone")]
        if crate::solo::con_motor() {
            let (params, estado) = (_params.clone(), _estado.clone());
            thread::spawn(move || crate::motor::vigilar(debil, params, estado));
            return Self { pizarra };
        }
        thread::spawn(move || vigilar(debil));
        Self { pizarra }
    }

    pub fn informe(&self) -> Option<Informe> {
        self.pizarra.try_lock().ok().map(|p| p.informe.clone())
    }

    pub fn elegir(&self, captura: bool, nuevo: &Dispositivo) {
        let Ok(mut p) = self.pizarra.lock() else { return };
        let lista = if captura { &p.informe.entradas } else { &p.informe.salidas };
        let actual = if captura { &p.entrada } else { &p.salida };
        let viejo = actual.as_ref().and_then(|n| lista.iter().find(|d| d.nodo == *n)).cloned();
        if let Some(viejo) = viejo {
            p.soltar.push((viejo, captura));
        }
        let elegido = Some(nuevo.nodo.clone());
        if captura {
            p.entrada = elegido;
        } else {
            p.salida = elegido;
        }
        p.urgente = true;
    }
}

pub(crate) fn faltante(entrada: bool, salida: bool) -> Option<&'static str> {
    match (entrada, salida) {
        (true, true) => Some("Interfaz desconectada"),
        (true, false) => Some("Entrada desconectada"),
        (false, true) => Some("Salida desconectada"),
        (false, false) => None,
    }
}

fn revisar(entrada: &Option<String>, salida: &Option<String>) -> (Informe, bool) {
    let (entradas, salidas) = (dispositivos(true), dispositivos(false));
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
    if entradas.is_empty() && salidas.is_empty() {
        aviso = Some("PipeWire no disponible".to_string());
    }
    let sano = aviso.is_none();
    (Informe { entradas, salidas, aviso, retraso_ms: None }, sano)
}

fn vigilar(pizarra: Weak<Mutex<Pizarra>>) {
    let mut ultima: Option<(Instant, bool)> = None;
    loop {
        let Some(viva) = pizarra.upgrade() else { return };
        let toca = {
            let Ok(mut p) = viva.lock() else { return };
            let vencida = ultima.is_none_or(|(t, sano)| t.elapsed() > if sano { TRANQUILO } else { INQUIETO });
            (vencida || std::mem::take(&mut p.urgente)).then(|| (p.entrada.clone(), p.salida.clone(), std::mem::take(&mut p.soltar)))
        };
        if let Some((entrada, salida, soltar)) = toca {
            soltar.iter().for_each(|(d, captura)| desconectar_dispositivo(d, *captura));
            let (informe, sano) = revisar(&entrada, &salida);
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
    fn dice_que_se_desconecto() {
        assert_eq!(faltante(false, false), None);
        assert_eq!(faltante(true, false), Some("Entrada desconectada"));
        assert_eq!(faltante(false, true), Some("Salida desconectada"));
        assert_eq!(faltante(true, true), Some("Interfaz desconectada"));
    }
}
