use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{mpsc, Mutex};

use ia_flujo::chat::{Conexion, IaLocal, Protocolo};
use musa_catalogo::{Gabinete, PedalId, Preset};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::idioma::{self, tr, Idioma};

pub const SERVICIOS: [(&str, &str); 5] = [
    ("OpenRouter", "https://openrouter.ai/api/v1"),
    ("OpenAI", "https://api.openai.com/v1"),
    ("Gemini", "https://generativelanguage.googleapis.com/v1beta/openai"),
    ("Groq", "https://api.groq.com/openai/v1"),
    ("Otro", ""),
];
const NOMBRE_MAXIMO: usize = 40;

pub struct Tarea<T>(Mutex<mpsc::Receiver<T>>);

impl<T: Send + 'static> Tarea<T> {
    pub fn lanzar(trabajo: impl FnOnce() -> T + Send + 'static) -> Self {
        let (envia, recibe) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = envia.send(trabajo());
        });
        Self(Mutex::new(recibe))
    }

    pub fn recibir(tarea: &mut Option<Self>) -> Option<T> {
        let recibe = tarea.as_mut()?.0.get_mut().ok()?;
        match recibe.try_recv() {
            Ok(valor) => {
                *tarea = None;
                Some(valor)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                *tarea = None;
                None
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub enum Fuente {
    #[default]
    Auto,
    Local {
        programa: String,
        modelo: String,
    },
    Clave,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default)]
pub struct AjustesOraculo {
    pub fuente: Fuente,
    pub servicio: String,
    pub url: String,
    pub modelo: String,
    pub clave: String,
}

fn archivo() -> PathBuf {
    crate::solo::carpeta_config().join("oraculo.json")
}

impl AjustesOraculo {
    pub fn leer() -> Self {
        std::fs::read_to_string(archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn guardar(&self) -> std::io::Result<()> {
        let ruta = archivo();
        std::fs::create_dir_all(crate::solo::carpeta_config())?;
        let temporal = ruta.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut opciones = std::fs::OpenOptions::new();
        opciones.write(true).create_new(true);
        #[cfg(unix)]
        opciones.mode(0o600);
        let mut f = opciones.open(&temporal)?;
        f.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
        std::fs::rename(temporal, ruta)
    }

    pub fn indice_servicio(&self) -> usize {
        SERVICIOS.iter().position(|(n, _)| *n == self.servicio).unwrap_or(0)
    }

    pub fn direccion(&self) -> &str {
        match SERVICIOS[self.indice_servicio()].1 {
            "" => self.url.trim(),
            url => url,
        }
    }

    fn con_clave(&self) -> Option<Conexion> {
        let propia = self.indice_servicio() == SERVICIOS.len() - 1;
        let lista = !self.modelo.trim().is_empty() && !self.direccion().is_empty() && (propia || !self.clave.trim().is_empty());
        lista.then(|| Conexion {
            protocolo: Protocolo::Chat,
            url: self.direccion().into(),
            modelo: self.modelo.trim().into(),
            clave: Some(self.clave.clone()),
        })
    }

    pub fn conexion(&self, locales: &[IaLocal]) -> Option<Conexion> {
        let local = |ia: &IaLocal, modelo: &str| Conexion {
            protocolo: ia.protocolo,
            url: ia.url.clone(),
            modelo: modelo.into(),
            clave: None,
        };
        let elegida = match &self.fuente {
            Fuente::Clave => return self.con_clave(),
            Fuente::Local { programa, modelo } => locales.iter().find(|ia| ia.nombre == programa && ia.modelos.contains(modelo)).map(|ia| local(ia, modelo)),
            Fuente::Auto => None,
        };
        elegida
            .or_else(|| locales.iter().find_map(|ia| Some(local(ia, ia.modelos.first()?))))
            .or_else(|| if self.fuente == Fuente::Auto { self.con_clave() } else { None })
    }
}

pub fn modelo_corto(modelo: &str) -> String {
    let nombre = modelo.rsplit('/').next().unwrap_or(modelo);
    let nombre = nombre.strip_suffix(":latest").unwrap_or(nombre);
    match nombre.split_once("-GGUF") {
        Some((corto, _)) => corto.to_string(),
        None => nombre.to_string(),
    }
}

struct Estilo {
    nombre: &'static str,
    describe: &'static str,
    pistas: &'static [&'static str],
    pedales: &'static [(PedalId, &'static [(&'static str, f32)])],
}

use PedalId::*;

const ESTILOS: &[Estilo] = &[
    Estilo { nombre: "limpio", describe: "seco, natural", pistas: &["limpi", "seco", "clean"], pedales: &[
        (Compresor, &[("umbral_db", -20.0), ("ratio", 3.0), ("ataque_ms", 20.0), ("release_ms", 200.0), ("ganancia_db", 3.0)]),
        (Eq, &[("agudos_db", 2.0)]),
    ] },
    Estilo { nombre: "jazz", describe: "cálido, suave", pistas: &["jazz", "bossa"], pedales: &[
        (Compresor, &[("umbral_db", -20.0), ("ratio", 2.5), ("ataque_ms", 25.0), ("release_ms", 200.0), ("ganancia_db", 2.0)]),
        (Eq, &[("graves_db", 2.0), ("medios_db", 1.0), ("agudos_db", -5.0)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.4), ("amortiguacion", 0.6), ("mezcla", 0.15)]),
    ] },
    Estilo { nombre: "funk", describe: "rítmico, disco", pistas: &["funk", "disco"], pedales: &[
        (Compresor, &[("umbral_db", -26.0), ("ratio", 5.0), ("ataque_ms", 6.0), ("release_ms", 100.0), ("ganancia_db", 5.0)]),
        (Eq, &[("graves_db", -3.0), ("medios_db", 1.0), ("agudos_db", 4.0)]),
        (Phaser, &[("velocidad_hz", 0.4), ("profundidad", 0.6), ("realimentacion", 0.4), ("mezcla", 0.35)]),
        (Reverb, &[("tipo", 1.0), ("tamano", 0.25), ("amortiguacion", 0.5), ("mezcla", 0.1)]),
    ] },
    Estilo { nombre: "reggae", describe: "ska, dub", pistas: &["reggae", "ska", "dub"], pedales: &[
        (Compresor, &[("umbral_db", -22.0), ("ratio", 4.0), ("ataque_ms", 10.0), ("release_ms", 120.0), ("ganancia_db", 3.0)]),
        (Eq, &[("graves_db", -2.0), ("medios_db", 1.0), ("agudos_db", 2.0)]),
        (Delay, &[("tipo", 1.0), ("tiempo_ms", 380.0), ("realimentacion", 0.45), ("mezcla", 0.28)]),
        (Reverb, &[("tipo", 2.0), ("tamano", 0.45), ("amortiguacion", 0.4), ("mezcla", 0.2)]),
    ] },
    Estilo { nombre: "country", describe: "rockabilly", pistas: &["country", "rockabilly", "folk"], pedales: &[
        (Compresor, &[("umbral_db", -24.0), ("ratio", 4.0), ("ataque_ms", 8.0), ("release_ms", 120.0), ("ganancia_db", 4.0)]),
        (Eq, &[("graves_db", -1.0), ("medios_db", 1.0), ("agudos_db", 4.0)]),
        (Delay, &[("tipo", 1.0), ("tiempo_ms", 120.0), ("realimentacion", 0.15), ("mezcla", 0.28)]),
        (Reverb, &[("tipo", 2.0), ("tamano", 0.3), ("amortiguacion", 0.5), ("mezcla", 0.14)]),
    ] },
    Estilo { nombre: "surf", describe: "playa, años 60", pistas: &["surf", "playa"], pedales: &[
        (Compresor, &[("umbral_db", -20.0), ("ratio", 3.0), ("ataque_ms", 15.0), ("release_ms", 150.0), ("ganancia_db", 3.0)]),
        (Eq, &[("graves_db", -1.0), ("agudos_db", 4.0)]),
        (Tremolo, &[("velocidad_hz", 6.0), ("profundidad", 0.4)]),
        (Reverb, &[("tipo", 2.0), ("tamano", 0.6), ("amortiguacion", 0.35), ("mezcla", 0.42)]),
    ] },
    Estilo { nombre: "blues", describe: "soul", pistas: &["blues", "soul"], pedales: &[
        (Overdrive, &[("modo", 1.0), ("ganancia_db", 16.0), ("tono", 0.5), ("mezcla", 1.0), ("medios_db", 3.0)]),
        (Delay, &[("tipo", 1.0), ("tiempo_ms", 320.0), ("realimentacion", 0.2), ("mezcla", 0.12)]),
        (Reverb, &[("tipo", 2.0), ("tamano", 0.35), ("amortiguacion", 0.5), ("mezcla", 0.18)]),
    ] },
    Estilo { nombre: "rock", describe: "clásico, años 70", pistas: &["rock", "crunch"], pedales: &[
        (Overdrive, &[("modo", 2.0), ("ganancia_db", 22.0), ("tono", 0.55), ("mezcla", 1.0), ("graves_db", 1.0), ("medios_db", 3.0)]),
        (Eq, &[("graves_db", 1.0), ("medios_db", 1.0), ("agudos_db", 1.0)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.35), ("amortiguacion", 0.5), ("mezcla", 0.15)]),
    ] },
    Estilo { nombre: "hard_rock", describe: "solos, años 80", pistas: &["hard rock", "solo", "lead", "ozzy", "slash"], pedales: &[
        (Overdrive, &[("modo", 3.0), ("ganancia_db", 28.0), ("tono", 0.56), ("mezcla", 1.0), ("medios_db", 4.0)]),
        (Eq, &[("graves_db", 1.0), ("medios_db", 2.0), ("agudos_db", 1.0)]),
        (Delay, &[("tipo", 0.0), ("tiempo_ms", 370.0), ("realimentacion", 0.35), ("mezcla", 0.26)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.45), ("amortiguacion", 0.5), ("mezcla", 0.18)]),
    ] },
    Estilo { nombre: "punk", describe: "garage, crudo", pistas: &["punk", "garage"], pedales: &[
        (Overdrive, &[("modo", 3.0), ("ganancia_db", 26.0), ("tono", 0.6), ("mezcla", 1.0), ("medios_db", 2.0)]),
        (Eq, &[("medios_db", 2.0), ("agudos_db", 2.0)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.2), ("amortiguacion", 0.5), ("mezcla", 0.07)]),
    ] },
    Estilo { nombre: "grunge", describe: "años 90, alternativo", pistas: &["grunge", "nirvana", "alternativ"], pedales: &[
        (Overdrive, &[("modo", 3.0), ("ganancia_db", 32.0), ("tono", 0.5), ("mezcla", 1.0), ("graves_db", 2.0), ("medios_db", 1.0)]),
        (Chorus, &[("velocidad_hz", 0.8), ("profundidad", 0.4), ("mezcla", 0.22)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.4), ("amortiguacion", 0.5), ("mezcla", 0.13)]),
    ] },
    Estilo { nombre: "stoner", describe: "fuzz, desierto", pistas: &["stoner", "fuzz", "doom"], pedales: &[
        (Overdrive, &[("modo", 4.0), ("ganancia_db", 34.0), ("tono", 0.42), ("mezcla", 1.0), ("graves_db", 3.0), ("medios_db", 1.0)]),
        (Eq, &[("graves_db", 1.0), ("medios_db", 1.0), ("agudos_db", -1.0)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.4), ("amortiguacion", 0.6), ("mezcla", 0.12)]),
    ] },
    Estilo { nombre: "metal", describe: "pesado, agresivo", pistas: &["metal", "thrash", "djent"], pedales: &[
        (Puerta, &[("umbral_db", -58.0), ("release_ms", 90.0), ("antisiseo", 0.5)]),
        (Overdrive, &[("modo", 5.0), ("ganancia_db", 34.0), ("tono", 0.55), ("mezcla", 1.0), ("graves_db", 2.0), ("medios_db", -1.0)]),
        (Eq, &[("graves_db", 2.0), ("medios_db", -1.0), ("agudos_db", 2.0)]),
        (Reverb, &[("tipo", 0.0), ("tamano", 0.2), ("amortiguacion", 0.6), ("mezcla", 0.06)]),
    ] },
    Estilo { nombre: "ochentero", describe: "new wave, pop", pistas: &["ochenter", "new wave", "synthwave", "80s"], pedales: &[
        (Compresor, &[("umbral_db", -20.0), ("ratio", 3.0), ("ataque_ms", 25.0), ("release_ms", 200.0), ("ganancia_db", 3.0)]),
        (Eq, &[("graves_db", -3.0), ("medios_db", -1.0), ("agudos_db", 4.0)]),
        (Chorus, &[("velocidad_hz", 0.9), ("profundidad", 0.65), ("mezcla", 0.5)]),
        (Delay, &[("tipo", 0.0), ("tiempo_ms", 450.0), ("realimentacion", 0.4), ("mezcla", 0.28), ("ping_pong", 1.0)]),
        (Reverb, &[("tipo", 1.0), ("tamano", 0.75), ("amortiguacion", 0.3), ("mezcla", 0.3)]),
    ] },
    Estilo { nombre: "shoegaze", describe: "dream pop, soñador", pistas: &["shoegaze", "dream"], pedales: &[
        (Overdrive, &[("modo", 1.0), ("ganancia_db", 22.0), ("tono", 0.5), ("mezcla", 0.8)]),
        (Chorus, &[("velocidad_hz", 0.5), ("profundidad", 0.7), ("mezcla", 0.45)]),
        (Delay, &[("tipo", 3.0), ("tiempo_ms", 420.0), ("realimentacion", 0.45), ("mezcla", 0.32)]),
        (Reverb, &[("tipo", 4.0), ("tamano", 0.85), ("amortiguacion", 0.4), ("mezcla", 0.42)]),
    ] },
    Estilo { nombre: "ambiental", describe: "espacial, triste, cielo", pistas: &["ambient", "espacial", "etere", "spacey", "ethereal"], pedales: &[
        (Compresor, &[("umbral_db", -28.0), ("ratio", 4.0), ("ataque_ms", 30.0), ("release_ms", 400.0), ("ganancia_db", 5.0)]),
        (Chorus, &[("velocidad_hz", 0.4), ("profundidad", 0.5), ("mezcla", 0.3)]),
        (Delay, &[("tipo", 3.0), ("tiempo_ms", 500.0), ("realimentacion", 0.45), ("mezcla", 0.32), ("ping_pong", 1.0)]),
        (Reverb, &[("tipo", 3.0), ("tamano", 0.9), ("amortiguacion", 0.4), ("mezcla", 0.4), ("brillo", 0.4)]),
    ] },
    Estilo { nombre: "psicodelico", describe: "Pink Floyd, viaje", pistas: &["psicodel", "psychedel", "pink floyd"], pedales: &[
        (Overdrive, &[("modo", 1.0), ("ganancia_db", 14.0), ("tono", 0.5), ("mezcla", 1.0), ("medios_db", 2.0)]),
        (Phaser, &[("velocidad_hz", 0.3), ("profundidad", 0.7), ("realimentacion", 0.5), ("mezcla", 0.42)]),
        (Delay, &[("tipo", 1.0), ("tiempo_ms", 440.0), ("realimentacion", 0.45), ("mezcla", 0.32)]),
        (Reverb, &[("tipo", 1.0), ("tamano", 0.6), ("amortiguacion", 0.4), ("mezcla", 0.24)]),
    ] },
    Estilo { nombre: "bajo", describe: "bajo limpio", pistas: &[], pedales: &[
        (Compresor, &[("umbral_db", -24.0), ("ratio", 4.0), ("ataque_ms", 20.0), ("release_ms", 200.0), ("ganancia_db", 5.0)]),
        (Eq, &[("graves_db", 2.0), ("agudos_db", 1.0)]),
    ] },
    Estilo { nombre: "bajo_funk", describe: "bajo slap", pistas: &["funk", "slap", "disco"], pedales: &[
        (Compresor, &[("umbral_db", -22.0), ("ratio", 4.0), ("ataque_ms", 10.0), ("release_ms", 120.0), ("ganancia_db", 5.0)]),
        (Eq, &[("graves_db", 2.0), ("medios_db", -2.0), ("agudos_db", 4.0)]),
    ] },
    Estilo { nombre: "bajo_sucio", describe: "bajo con distorsión", pistas: &["distor", "suci", "dirty", "rock", "metal", "punk", "fuzz"], pedales: &[
        (Overdrive, &[("modo", 1.0), ("ganancia_db", 20.0), ("tono", 0.45), ("mezcla", 0.6), ("graves_db", 1.0)]),
        (Compresor, &[("umbral_db", -24.0), ("ratio", 4.0), ("ataque_ms", 15.0), ("release_ms", 150.0), ("ganancia_db", 5.0)]),
        (Eq, &[("graves_db", 2.0), ("medios_db", 1.0), ("agudos_db", 1.0)]),
    ] },
    Estilo { nombre: "bajo_sinte", describe: "bajo electrónico", pistas: &["synth", "sinte", "electr"], pedales: &[
        (Octavador, &[("tipo", 0.0), ("intervalo_1", -12.0), ("nivel_1", 0.8), ("nivel_2", 0.0), ("directo", 0.6)]),
        (Compresor, &[("umbral_db", -24.0), ("ratio", 5.0), ("ataque_ms", 10.0), ("release_ms", 150.0), ("ganancia_db", 5.0)]),
        (Eq, &[("graves_db", 2.0), ("agudos_db", -2.0)]),
        (Chorus, &[("velocidad_hz", 0.6), ("profundidad", 0.4), ("mezcla", 0.25)]),
    ] },
];

type Extra = (&'static str, PedalId, &'static [(&'static str, f32)]);

const EXTRAS: &[Extra] = &[
    ("chorus", Chorus, &[]),
    ("flanger", Flanger, &[]),
    ("phaser", Phaser, &[]),
    ("tremolo", Tremolo, &[]),
    ("doblador", Doblador, &[]),
    ("doubler", Doblador, &[]),
    ("dos guitarras", Doblador, &[]),
    ("octava", Octavador, &[]),
    ("octave", Octavador, &[]),
    ("reversa", Delay, &[("tipo", 2.0)]),
    ("reverse", Delay, &[("tipo", 2.0)]),
    ("shimmer", Reverb, &[("tipo", 3.0), ("tamano", 0.85), ("mezcla", 0.35)]),
    ("resorte", Reverb, &[("tipo", 2.0)]),
    ("spring reverb", Reverb, &[("tipo", 2.0)]),
    ("delay", Delay, &[]),
    ("reverb", Reverb, &[]),
];

fn simplificar(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

fn menciona(texto: &str, palabra: &str) -> bool {
    texto.match_indices(palabra).any(|(i, _)| {
        let antes = &texto[..i];
        let anterior = antes.split_whitespace().next_back().unwrap_or_default();
        !antes.chars().next_back().is_some_and(char::is_alphanumeric) && !matches!(anterior, "sin" | "no" | "nada" | "menos" | "without" | "less")
    })
}

fn es_para_bajo(texto: &str) -> bool {
    let palabras: Vec<&str> = texto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    palabras.iter().enumerate().any(|(i, p)| {
        matches!(*p, "bajo" | "bass" | "bajista") && !(i > 0 && matches!(palabras[i - 1], "mas" | "volumen" | "tono" | "muy" | "sonido" | "more" | "less" | "extra"))
    })
}

fn candidatos(peticion: &str) -> Vec<&'static Estilo> {
    let texto = simplificar(peticion);
    let bajo = es_para_bajo(&texto);
    let grupo: Vec<&Estilo> = ESTILOS.iter().filter(|e| !bajo || e.nombre.starts_with("bajo")).collect();
    let nombrados: Vec<&Estilo> = grupo.iter().copied().filter(|e| (bajo || !e.nombre.starts_with("bajo")) && e.pistas.iter().any(|p| menciona(&texto, p))).collect();
    if nombrados.is_empty() {
        grupo
    } else {
        nombrados
    }
}

fn esquema(peticion: &str) -> Value {
    let estilos: Vec<&str> = candidatos(peticion).iter().map(|e| e.nombre).collect();
    let cambio = json!({ "type": "integer", "enum": [-2, -1, 0, 1, 2] });
    json!({
        "type": "object",
        "properties": {
            "estilo": { "type": "string", "enum": estilos },
            "distorsion": cambio,
            "espacio": cambio,
            "brillo": cambio,
            "nombre": { "type": "string" }
        },
        "required": ["estilo", "distorsion", "espacio", "brillo", "nombre"],
        "additionalProperties": false
    })
}

fn instrucciones(peticion: &str, idioma: Idioma) -> String {
    let (lengua, ejemplo) = match idioma {
        Idioma::Es => ("español", "Eco de Piedra"),
        Idioma::En => ("inglés", "Stone Echo"),
    };
    let lista: String = candidatos(peticion).iter().map(|e| format!("{}: {}\n", e.nombre, e.describe)).collect();
    format!(
        "Elige el estilo que mejor describe el sonido pedido para guitarra o bajo.\nEstilos:\n{lista}\
distorsion, espacio (eco) y brillo: 0 normal, 1 o 2 si piden más, -1 o -2 si piden menos.\n\
nombre: 2 palabras poéticas en {lengua}.\n\
Responde solo con JSON. Ejemplo: \"rock con mucho eco\" = {{\"estilo\":\"rock\",\"distorsion\":0,\"espacio\":2,\"brillo\":0,\"nombre\":\"{ejemplo}\"}}"
    )
}

#[derive(Deserialize)]
struct Receta {
    estilo: String,
    #[serde(default)]
    distorsion: f32,
    #[serde(default)]
    espacio: f32,
    #[serde(default)]
    brillo: f32,
    #[serde(default)]
    nombre: String,
}

fn nombre_limpio(nombre: &str) -> String {
    let limpio: String = nombre.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(NOMBRE_MAXIMO).collect();
    if limpio.is_empty() {
        tr("Voz del Oráculo").into()
    } else {
        limpio
    }
}

fn cocinar(receta: &Receta, peticion: &str) -> Preset {
    let candidatos = candidatos(peticion);
    let estilo = candidatos.iter().find(|e| e.nombre == receta.estilo).unwrap_or(&candidatos[0]);
    let creado = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut preset = musa_catalogo::preset_nuevo(nombre_limpio(&receta.nombre), uuid::Uuid::new_v4().to_string(), creado);
    preset.descripcion = "Pedido al Oráculo".into();
    preset.peticion_original = peticion.trim().into();
    if estilo.nombre.starts_with("bajo") {
        preset.gabinete = Gabinete::Bajo;
    }
    let mut poner = |id: PedalId, valores: &[(&str, f32)]| {
        if let Some(pedal) = preset.pedales.get_mut(&id) {
            pedal.activo = true;
            pedal.valores.extend(valores.iter().map(|(k, v)| (k.to_string(), *v)));
        }
    };
    estilo.pedales.iter().for_each(|(id, valores)| poner(*id, valores));
    let texto = simplificar(peticion);
    let [mas_distorsion, mas_espacio, mas_brillo] = [receta.distorsion, receta.espacio, receta.brillo].map(|v| if v.is_finite() { v.clamp(-2.0, 2.0) } else { 0.0 });
    let tiene = |id: PedalId| estilo.pedales.iter().any(|(p, _)| *p == id);
    if mas_distorsion > 0.0 && !tiene(Overdrive) && texto.contains("distor") {
        poner(Overdrive, &[("modo", 1.0), ("ganancia_db", 14.0), ("mezcla", 1.0)]);
    }
    if mas_espacio > 0.0 && !tiene(Reverb) && estilo.nombre != "limpio" || mas_espacio > 1.0 && !tiene(Reverb) {
        poner(Reverb, &[("tipo", 0.0), ("tamano", 0.5), ("mezcla", 0.14)]);
    }
    if mas_brillo != 0.0 {
        poner(Eq, &[]);
    }
    for (palabra, id, valores) in EXTRAS {
        if menciona(&texto, palabra) && (!tiene(*id) || !valores.is_empty()) {
            poner(*id, valores);
        }
    }
    let mut mover = |id: PedalId, clave: &str, f: &dyn Fn(f32) -> f32| {
        if let Some(v) = preset.pedales.get_mut(&id).filter(|p| p.activo).and_then(|p| p.valores.get_mut(clave)) {
            *v = f(*v);
        }
    };
    mover(Overdrive, "ganancia_db", &|v| (v + 5.0 * mas_distorsion).max(4.0));
    mover(Overdrive, "tono", &|v| v + 0.06 * mas_brillo);
    mover(Eq, "agudos_db", &|v| (v + 2.0 * mas_brillo).clamp(-8.0, 7.0));
    for id in [Delay, Reverb] {
        mover(id, "mezcla", &|v| (v * (1.0 + 0.35 * mas_espacio)).min(v.max(0.5)));
    }
    mover(Reverb, "tamano", &|v| v + 0.08 * mas_espacio);
    for (palabra, id) in [("reverb", Reverb), ("delay", Delay), ("eco", Delay), ("echo", Delay), ("chorus", Chorus), ("phaser", Phaser), ("tremolo", Tremolo), ("distor", Overdrive)] {
        let negado = ["sin", "nada de", "no", "without"].iter().any(|n| format!(" {texto}").contains(&format!(" {n} {palabra}")));
        if let Some(p) = preset.pedales.get_mut(&id).filter(|_| negado) {
            p.activo = false;
        }
    }
    musa_catalogo::validar(&mut preset.pedales);
    preset
}

pub fn pedir(conexion: &Conexion, peticion: &str) -> Result<(Preset, f32), String> {
    let respuesta = ia_flujo::chat::preguntar(conexion, &instrucciones(peticion, idioma::actual()), peticion, &esquema(peticion)).map_err(|e| e.to_string())?;
    let receta: Receta = serde_json::from_value(respuesta).map_err(|_| "El modelo no siguió las instrucciones".to_string())?;
    let preset = cocinar(&receta, peticion);
    let nivel = crate::presets::calibrar(&preset);
    Ok((preset, nivel))
}

pub fn probar(conexion: &Conexion) -> Result<u64, String> {
    let inicio = std::time::Instant::now();
    let esquema = json!({ "type": "object", "properties": { "listo": { "type": "boolean" } }, "required": ["listo"], "additionalProperties": false });
    ia_flujo::chat::preguntar(conexion, "Responde solo con JSON: {\"listo\": true}", "¿Listo?", &esquema)
        .map(|_| inicio.elapsed().as_secs().max(1))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receta(estilo: &str, distorsion: f32, espacio: f32, brillo: f32) -> Receta {
        Receta { estilo: estilo.into(), distorsion, espacio, brillo, nombre: "Prueba".into() }
    }

    fn nombres(peticion: &str) -> Vec<&'static str> {
        candidatos(peticion).iter().map(|e| e.nombre).collect()
    }

    #[test]
    fn las_palabras_claras_mandan() {
        assert_eq!(nombres("metal pesado y oscuro"), ["metal"]);
        assert_eq!(nombres("bajo funky"), ["bajo_funk"]);
        assert_eq!(nombres("un bajo gordo tipo synthwave"), ["bajo_sinte"]);
        assert_eq!(nombres("algo Psicodélico"), ["psicodelico"]);
        assert_eq!(nombres("un lead con distorsión, espacioso para solear"), ["hard_rock"]);
        assert_eq!(nombres("bajo").len(), 4);
        assert_eq!(nombres("algo triste para la noche").len(), ESTILOS.len());
        assert!(nombres("algo pesado pero sin metal").len() > 5);
        assert!(!nombres("con el volumen más bajo").iter().all(|n| n.starts_with("bajo")));
    }

    #[test]
    fn toda_receta_da_un_preset_sano() {
        for estilo in ESTILOS {
            for (d, e, b) in [(0.0, 0.0, 0.0), (2.0, 2.0, 2.0), (-2.0, -2.0, -2.0), (f32::NAN, 99.0, -99.0)] {
                let peticion = if estilo.nombre.starts_with("bajo") { "bajo" } else { "algo" };
                let p = cocinar(&receta(estilo.nombre, d, e, b), peticion);
                let mut validado = p.pedales.clone();
                musa_catalogo::validar(&mut validado);
                assert_eq!(p.pedales, validado);
                assert!(p.pedales[&Puerta].activo);
                assert!(p.pedales[&Reverb].valores["mezcla"] <= 0.5 && p.pedales[&Delay].valores["mezcla"] <= 0.5);
                assert!(estilo.pedales.iter().all(|(id, _)| p.pedales[id].activo), "{}", estilo.nombre);
                assert_eq!(p.gabinete == Gabinete::Bajo, estilo.nombre.starts_with("bajo"));
            }
        }
    }

    #[test]
    fn los_estilos_solo_usan_perillas_que_existen() {
        let todos = ESTILOS.iter().flat_map(|e| e.pedales.iter().map(|(id, v)| (*id, *v))).chain(EXTRAS.iter().map(|(_, id, v)| (*id, *v)));
        for (id, valores) in todos {
            for (clave, valor) in valores {
                let p = musa_catalogo::spec(id).params.iter().find(|p| p.clave == *clave).unwrap_or_else(|| panic!("{id:?} no tiene {clave}"));
                assert!((p.min..=p.max).contains(valor), "{id:?} {clave} {valor}");
            }
        }
    }

    #[test]
    fn obedece_lo_que_se_pide_por_nombre() {
        let p = cocinar(&receta("psicodelico", 0.0, 0.0, 0.0), "algo tipo pink floyd con flanger");
        assert!(p.pedales[&Flanger].activo);
        let p = cocinar(&receta("ochentero", 0.0, 2.0, 0.0), "ochentero sin reverb");
        assert!(!p.pedales[&Reverb].activo && p.pedales[&Delay].activo);
        let p = cocinar(&receta("inventado", 0.0, 0.0, 0.0), "surf");
        assert!(p.pedales[&Tremolo].activo);
        let suave = cocinar(&receta("rock", -2.0, 0.0, 0.0), "rock").pedales[&Overdrive].valores["ganancia_db"];
        let duro = cocinar(&receta("rock", 2.0, 0.0, 0.0), "rock").pedales[&Overdrive].valores["ganancia_db"];
        assert!(duro > suave + 15.0);
    }

    #[test]
    fn entiende_ingles() {
        let activo = |peticion: &str, estilo: &str, id: PedalId| cocinar(&receta(estilo, 0.0, 0.0, 0.0), peticion).pedales[&id].activo;
        assert!(activo("surf", "surf", Reverb) && !activo("surf without reverb", "surf", Reverb));
        assert!(!activo("surf, no reverb", "surf", Reverb) && activo("piano reverb surf", "surf", Reverb));
        assert!(!activo("reggae without echo", "reggae", Delay));
        assert!(activo("clean with octave", "limpio", Octavador) && !activo("clean without octave", "limpio", Octavador));
        assert!(es_para_bajo("funky bass") && !es_para_bajo("rock with more bass"));
        assert_eq!(candidatos("psychedelic lead")[0].nombre, "hard_rock");
        assert!(instrucciones("rock", Idioma::En).contains("en inglés") && instrucciones("rock", Idioma::Es).contains("en español"));
    }

    #[test]
    fn el_nombre_siempre_sirve() {
        assert_eq!(nombre_limpio("  \n "), "Voz del Oráculo");
        assert_eq!(nombre_limpio("Eco\n de  Piedra"), "Eco de Piedra");
        assert_eq!(nombre_limpio(&"ñ".repeat(90)).chars().count(), NOMBRE_MAXIMO);
    }

    #[test]
    fn elige_local_y_si_no_hay_usa_la_clave() {
        let locales = [IaLocal { nombre: "Ollama", protocolo: Protocolo::Ollama, url: "u".into(), modelos: vec!["a".into(), "b".into()] }];
        let mut a = AjustesOraculo::default();
        assert!(a.conexion(&[]).is_none());
        assert_eq!(a.conexion(&locales).unwrap().modelo, "a");
        a.fuente = Fuente::Local { programa: "Ollama".into(), modelo: "b".into() };
        assert_eq!(a.conexion(&locales).unwrap().modelo, "b");
        a.fuente = Fuente::Local { programa: "Ollama".into(), modelo: "borrado".into() };
        assert_eq!(a.conexion(&locales).unwrap().modelo, "a");
        (a.clave, a.modelo) = ("k".into(), "m".into());
        assert!(a.conexion(&[]).is_none());
        a.fuente = Fuente::Auto;
        assert_eq!(a.conexion(&[]).unwrap().url, SERVICIOS[0].1);
        a.fuente = Fuente::Clave;
        assert_eq!(a.conexion(&locales).unwrap().modelo, "m");
        a.clave.clear();
        assert!(a.conexion(&locales).is_none());
    }

    #[test]
    fn nombres_de_modelo_cortos() {
        assert_eq!(modelo_corto("hf.co/LiquidAI/LFM3-1.7B-GGUF:Q4_0"), "LFM3-1.7B");
        assert_eq!(modelo_corto("mistral:latest"), "mistral");
        assert_eq!(modelo_corto("qwen:4b"), "qwen:4b");
    }

    #[test]
    #[ignore = "necesita una IA local"]
    fn pide_de_verdad() {
        let conexion = AjustesOraculo::default().conexion(&ia_flujo::chat::detectar()).unwrap();
        for peticion in std::env::var("MUSA_PEDIDOS").unwrap_or("surf de los 60|como incubus".into()).split('|') {
            let inicio = std::time::Instant::now();
            let (p, nivel) = pedir(&conexion, peticion).unwrap();
            let on: Vec<_> = p.pedales.iter().filter(|(_, c)| c.activo).map(|(id, _)| *id).collect();
            println!("{:3.0} s | {peticion} → {} {on:?} {nivel:.1} dB", inicio.elapsed().as_secs_f32(), p.nombre);
        }
    }
}
