use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const VERSION_PRESET: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PedalId {
    Puerta,
    Overdrive,
    Compresor,
    Eq,
    Chorus,
    Phaser,
    Tremolo,
    Delay,
    Reverb,
}

pub const PEDALES: usize = 9;

pub const ORDEN_CADENA: [PedalId; PEDALES] = [
    PedalId::Puerta,
    PedalId::Overdrive,
    PedalId::Compresor,
    PedalId::Eq,
    PedalId::Chorus,
    PedalId::Phaser,
    PedalId::Tremolo,
    PedalId::Delay,
    PedalId::Reverb,
];

#[derive(Debug)]
pub struct ParamSpec {
    pub clave: &'static str,
    pub nombre: &'static str,
    pub min: f32,
    pub max: f32,
    pub defecto: f32,
    pub discreto: bool,
    pub descripcion: &'static str,
}

#[derive(Debug)]
pub struct PedalSpec {
    pub id: PedalId,
    pub nombre: &'static str,
    pub descripcion: &'static str,
    pub params: &'static [ParamSpec],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PedalConfig {
    pub activo: bool,
    #[serde(default)]
    pub valores: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub version: u32,
    pub id: String,
    pub nombre: String,
    pub descripcion: String,
    pub peticion_original: String,
    pub creado: String,
    pub pedales: BTreeMap<PedalId, PedalConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetIa {
    pub nombre: String,
    pub descripcion: String,
    pub prompt_icono: String,
    pub pedales: BTreeMap<PedalId, PedalConfig>,
}

static CATALOGO: [PedalSpec; PEDALES] = [
    PedalSpec {
        id: PedalId::Puerta,
        nombre: "Puerta de ruido",
        descripcion: "Silencia el zumbido y el ruido cuando no estás tocando",
        params: &[
            ParamSpec {
                clave: "umbral_db",
                nombre: "Umbral",
                min: -80.0,
                max: -20.0,
                defecto: -65.0,
                discreto: false,
                descripcion: "Nivel bajo el cual se cierra; más alto calla más ruido pero puede cortar notas suaves",
            },
            ParamSpec {
                clave: "release_ms",
                nombre: "Liberación",
                min: 10.0,
                max: 500.0,
                defecto: 150.0,
                discreto: false,
                descripcion: "Qué tan lento se cierra; corto es seco y preciso, largo deja apagarse las notas",
            },
            ParamSpec {
                clave: "antisiseo",
                nombre: "Antisiseo",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                descripcion: "Quita el siseo en notas suaves sin opacar las fuertes; 0 apagado, 1 máximo",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Overdrive,
        nombre: "Overdrive",
        descripcion: "Saturación con tres caracteres: boost, overdrive o distorsión metal (modo 0, 1 o 2)",
        params: &[
            ParamSpec {
                clave: "ganancia_db",
                nombre: "Ganancia",
                min: 0.0,
                max: 45.0,
                defecto: 18.0,
                discreto: false,
                descripcion: "Cantidad de saturación; 0-10 es un boost limpio, 15-25 overdrive, 30-45 distorsión pesada",
            },
            ParamSpec {
                clave: "tono",
                nombre: "Tono",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                descripcion: "Brillo; bajo es oscuro y redondo, alto es brillante y agresivo",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 1.0,
                discreto: false,
                descripcion: "Proporción de señal saturada; 1 es todo saturado, valores bajos mezclan con el limpio",
            },
            ParamSpec {
                clave: "modo",
                nombre: "Carácter",
                min: 0.0,
                max: 2.0,
                defecto: 1.0,
                discreto: true,
                descripcion: "0 boost casi limpio, 1 overdrive cálido, 2 distorsión metalera apretada",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Compresor,
        nombre: "Compresor",
        descripcion: "Empareja el volumen: sostiene las notas y suaviza los ataques fuertes",
        params: &[
            ParamSpec {
                clave: "umbral_db",
                nombre: "Umbral",
                min: -50.0,
                max: 0.0,
                defecto: -20.0,
                discreto: false,
                descripcion: "Nivel a partir del cual comprime; más bajo comprime más",
            },
            ParamSpec {
                clave: "ratio",
                nombre: "Ratio",
                min: 1.0,
                max: 20.0,
                defecto: 4.0,
                discreto: false,
                descripcion: "Fuerza de la compresión; 2-3 sutil, 4-6 notable, más de 10 aplasta la dinámica",
            },
            ParamSpec {
                clave: "ataque_ms",
                nombre: "Ataque",
                min: 0.5,
                max: 100.0,
                defecto: 10.0,
                discreto: false,
                descripcion: "Qué tan rápido reacciona; lento deja pasar el golpe de la púa, rápido lo aplana",
            },
            ParamSpec {
                clave: "release_ms",
                nombre: "Liberación",
                min: 20.0,
                max: 1000.0,
                defecto: 120.0,
                discreto: false,
                descripcion: "Qué tan rápido suelta; largo da más sustain",
            },
            ParamSpec {
                clave: "ganancia_db",
                nombre: "Ganancia",
                min: 0.0,
                max: 24.0,
                defecto: 4.0,
                discreto: false,
                descripcion: "Volumen de salida para compensar lo que se comprimió",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Eq,
        nombre: "EQ",
        descripcion: "Ecualizador de tres bandas para dar color al tono",
        params: &[
            ParamSpec {
                clave: "graves_db",
                nombre: "Graves",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                descripcion: "Cuerpo y calidez; subirlo engorda el sonido, bajarlo lo aclara",
            },
            ParamSpec {
                clave: "medios_db",
                nombre: "Medios",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                descripcion: "Presencia; subirlo hace que la guitarra resalte, bajarlo da un sonido hueco y moderno",
            },
            ParamSpec {
                clave: "agudos_db",
                nombre: "Agudos",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                descripcion: "Brillo y aire; subirlo da claridad, bajarlo da un sonido oscuro y vintage",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Chorus,
        nombre: "Chorus",
        descripcion: "Duplica la señal con leves variaciones; sonido amplio, brillante y ondulante",
        params: &[
            ParamSpec {
                clave: "velocidad_hz",
                nombre: "Velocidad",
                min: 0.05,
                max: 5.0,
                defecto: 0.8,
                discreto: false,
                descripcion: "Rapidez de la ondulación; lento es etéreo, rápido es tipo vibrato",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                descripcion: "Intensidad de la ondulación; alto suena desafinado y acuático",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                descripcion: "Cantidad de efecto; 0.5 es el chorus clásico",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Phaser,
        nombre: "Phaser",
        descripcion: "Barrido que gira y se mueve; sonido setentero y psicodélico",
        params: &[
            ParamSpec {
                clave: "velocidad_hz",
                nombre: "Velocidad",
                min: 0.05,
                max: 5.0,
                defecto: 0.5,
                discreto: false,
                descripcion: "Rapidez del barrido; lento es hipnótico, rápido es agitado",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.7,
                discreto: false,
                descripcion: "Amplitud del barrido",
            },
            ParamSpec {
                clave: "realimentacion",
                nombre: "Realimentación",
                min: 0.0,
                max: 0.9,
                defecto: 0.4,
                discreto: false,
                descripcion: "Resonancia; alto da un silbido intenso y más psicodélico",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                descripcion: "Cantidad de efecto",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Tremolo,
        nombre: "Trémolo",
        descripcion: "Sube y baja el volumen rítmicamente; sonido surf y vintage",
        params: &[
            ParamSpec {
                clave: "velocidad_hz",
                nombre: "Velocidad",
                min: 0.5,
                max: 12.0,
                defecto: 5.0,
                discreto: false,
                descripcion: "Pulsaciones por segundo; 3-6 es el clásico surf",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.6,
                discreto: false,
                descripcion: "Qué tanto baja el volumen; 1 llega al silencio en cada pulso",
            },
            ParamSpec {
                clave: "forma",
                nombre: "Forma",
                min: 0.0,
                max: 1.0,
                defecto: 0.0,
                discreto: true,
                descripcion: "0 es onda suave (seno), 1 es entrecortado (cuadrada)",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Delay,
        nombre: "Delay",
        descripcion: "Repeticiones del sonido; de un eco corto a paisajes largos",
        params: &[
            ParamSpec {
                clave: "tiempo_ms",
                nombre: "Tiempo",
                min: 50.0,
                max: 1500.0,
                defecto: 350.0,
                discreto: false,
                descripcion: "Separación entre repeticiones; 80-150 es slapback, 300-600 ambiental",
            },
            ParamSpec {
                clave: "realimentacion",
                nombre: "Repeticiones",
                min: 0.0,
                max: 0.95,
                defecto: 0.4,
                discreto: false,
                descripcion: "Cuántas repeticiones; alto deja colas largas que se acumulan",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.35,
                discreto: false,
                descripcion: "Volumen de las repeticiones",
            },
            ParamSpec {
                clave: "ping_pong",
                nombre: "Ping-pong",
                min: 0.0,
                max: 1.0,
                defecto: 0.0,
                discreto: true,
                descripcion: "1 hace rebotar las repeticiones entre izquierda y derecha, muy espacial",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Reverb,
        nombre: "Reverb",
        descripcion: "Espacio y ambiente alrededor del sonido",
        params: &[
            ParamSpec {
                clave: "tamano",
                nombre: "Tamaño",
                min: 0.0,
                max: 1.0,
                defecto: 0.6,
                discreto: false,
                descripcion: "Tamaño del espacio; bajo es un cuarto chico, alto es una catedral",
            },
            ParamSpec {
                clave: "amortiguacion",
                nombre: "Amortiguación",
                min: 0.0,
                max: 1.0,
                defecto: 0.4,
                discreto: false,
                descripcion: "Absorción de agudos; alto suena cálido y oscuro, bajo brillante",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.3,
                discreto: false,
                descripcion: "Cantidad de ambiente; arriba de 0.5 suena lejano y etéreo",
            },
        ],
    },
];

pub fn catalogo() -> &'static [PedalSpec] {
    &CATALOGO
}

pub fn spec(id: PedalId) -> &'static PedalSpec {
    catalogo()
        .iter()
        .find(|pedal| pedal.id == id)
        .expect("todo PedalId está en el catálogo")
}

pub fn validar(pedales: &mut BTreeMap<PedalId, PedalConfig>) {
    for pedal in catalogo() {
        let config = pedales.entry(pedal.id).or_insert_with(|| PedalConfig {
            activo: false,
            valores: BTreeMap::new(),
        });
        config
            .valores
            .retain(|clave, _| pedal.params.iter().any(|p| p.clave == clave));
        for p in pedal.params {
            let valor = config
                .valores
                .entry(p.clave.to_string())
                .or_insert(p.defecto);
            *valor = valor.clamp(p.min, p.max);
            if p.discreto {
                *valor = valor.round();
            }
        }
    }
}

pub fn describir_para_llm() -> String {
    let mut texto = String::new();
    for pedal in catalogo() {
        let clave = serde_json::to_value(pedal.id).expect("PedalId siempre serializa");
        let params: Vec<String> = pedal
            .params
            .iter()
            .map(|p| format!("{} {}..{}", p.clave, p.min, p.max))
            .collect();
        texto.push_str(&format!(
            "- {} ({}): {}. {}\n",
            clave.as_str().unwrap_or_default(),
            pedal.nombre,
            params.join(", "),
            pedal.descripcion
        ));
    }
    texto
}

pub fn esquema_json() -> serde_json::Value {
    use serde_json::{json, Map};

    let mut pedales = Map::new();
    for pedal in catalogo() {
        let mut valores = Map::new();
        for p in pedal.params {
            let tipo = if p.discreto { "integer" } else { "number" };
            valores.insert(
                p.clave.to_string(),
                json!({ "type": tipo, "minimum": p.min, "maximum": p.max }),
            );
        }
        let claves: Vec<&str> = pedal.params.iter().map(|p| p.clave).collect();
        let nombre = serde_json::to_value(pedal.id).expect("PedalId siempre serializa");
        let nombre = nombre
            .as_str()
            .expect("PedalId serializa como texto")
            .to_string();
        pedales.insert(
            nombre,
            json!({
                "type": "object",
                "properties": {
                    "activo": { "type": "boolean" },
                    "valores": { "type": "object", "properties": valores, "required": claves }
                },
                "required": ["activo"]
            }),
        );
    }
    let requeridos: Vec<String> = pedales.keys().cloned().collect();
    json!({
        "type": "object",
        "properties": {
            "nombre": { "type": "string" },
            "descripcion": { "type": "string" },
            "prompt_icono": { "type": "string" },
            "pedales": { "type": "object", "properties": pedales, "required": requeridos }
        },
        "required": ["nombre", "descripcion", "prompt_icono", "pedales"]
    })
}

pub fn opciones(clave: &str) -> &'static [&'static str] {
    match clave {
        "modo" => &["Boost", "Drive", "Metal"],
        "forma" => &["Seno", "Cuadrada"],
        "ping_pong" => &["No", "Sí"],
        _ => &[],
    }
}

pub fn formatear_valor(spec: &ParamSpec, valor: f32) -> String {
    let clave = spec.clave;
    if let Some(nombre) = opciones(clave).get(valor.round().max(0.0) as usize) {
        return nombre.to_string();
    }
    if clave.ends_with("_db") {
        format!("{valor:+.1} dB")
    } else if clave.ends_with("_ms") {
        format!("{valor:.0} ms")
    } else if clave.ends_with("_hz") {
        format!("{valor:.2} Hz")
    } else if clave == "ratio" {
        format!("{valor:.1}:1")
    } else {
        format!("{:.0} %", valor * 100.0)
    }
}

pub fn slug(nombre: &str) -> String {
    use unicode_normalization::UnicodeNormalization;

    let mut salida = String::new();
    let mut guion_pendiente = false;
    for c in nombre.nfd().filter(|c| c.is_ascii() || c.is_alphanumeric()) {
        if c.is_ascii_alphanumeric() {
            if guion_pendiente && !salida.is_empty() {
                salida.push('-');
            }
            guion_pendiente = false;
            salida.push(c.to_ascii_lowercase());
        } else if !c.is_alphanumeric() {
            guion_pendiente = true;
        }
    }
    salida.truncate(48);
    let salida = salida.trim_end_matches('-').to_string();
    if salida.is_empty() {
        "preset".to_string()
    } else {
        salida
    }
}

pub fn leer_preset(ruta: &Path) -> Result<Preset, String> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    serde_json::from_str(&texto).map_err(|e| format!("{}: {e}", ruta.display()))
}

pub fn listar_presets(dir: &Path) -> Vec<(PathBuf, Preset)> {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut presets: Vec<(PathBuf, Preset)> = entradas
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|ruta| ruta.is_dir())
        .filter_map(|ruta| {
            let preset = leer_preset(&ruta.join("preset.json")).ok()?;
            Some((ruta, preset))
        })
        .collect();
    presets.sort_by(|a, b| (&a.1.creado, &a.1.id).cmp(&(&b.1.creado, &b.1.id)));
    presets
}

pub fn escribir_preset_atomico(dir_preset: &Path, preset: &Preset) -> std::io::Result<()> {
    std::fs::create_dir_all(dir_preset)?;
    let temporal = dir_preset.join("preset.json.tmp");
    let json = serde_json::to_string_pretty(preset).map_err(std::io::Error::other)?;
    std::fs::write(&temporal, json)?;
    std::fs::rename(&temporal, dir_preset.join("preset.json"))
}
