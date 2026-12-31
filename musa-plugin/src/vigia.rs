use std::sync::{Arc, Mutex};

use crate::params::MusaParams;
use crate::Estado;
use crate::solo::Dispositivo;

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
    pub(crate) soltar: Vec<(Dispositivo, bool)>,
    pub(crate) urgente: bool,
    pub(crate) informe: Informe,
}

#[derive(Default)]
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
        #[cfg(feature = "standalone")]
        {
            let debil = Arc::downgrade(&pizarra);
            let (params, estado) = (_params.clone(), _estado.clone());
            std::thread::spawn(move || {
                #[cfg(target_os = "linux")]
                if !crate::solo::con_motor() {
                    return crate::servidor::vigilar(debil, params, estado);
                }
                crate::motor::vigilar(debil, params, estado);
            });
        }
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
