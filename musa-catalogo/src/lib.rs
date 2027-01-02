use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const VERSION_PRESET: u32 = 2;
const NOMBRE_MAXIMO: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PedalId {
    Puerta,
    Octavador,
    Overdrive,
    Compresor,
    Eq,
    Chorus,
    Flanger,
    Phaser,
    Tremolo,
    Doblador,
    Delay,
    Reverb,
}

pub const PEDALES: usize = 12;

pub const ORDEN_CADENA: [PedalId; PEDALES] = [
    PedalId::Puerta,
    PedalId::Octavador,
    PedalId::Overdrive,
    PedalId::Compresor,
    PedalId::Eq,
    PedalId::Chorus,
    PedalId::Flanger,
    PedalId::Phaser,
    PedalId::Tremolo,
    PedalId::Doblador,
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
    pub tipos: &'static [u8],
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
    #[serde(serialize_with = "sin_doblador_ocioso")]
    pub pedales: BTreeMap<PedalId, PedalConfig>,
    #[serde(default)]
    pub gabinete: Gabinete,
}

fn sin_doblador_ocioso<S: serde::Serializer>(pedales: &BTreeMap<PedalId, PedalConfig>, s: S) -> Result<S::Ok, S::Error> {
    let ocioso = |config: &PedalConfig| {
        !config.activo && spec(PedalId::Doblador).params.iter().all(|p| config.valores.get(p.clave).is_none_or(|v| *v == p.defecto))
    };
    s.collect_map(pedales.iter().filter(|(id, config)| **id != PedalId::Doblador || !ocioso(config)))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gabinete {
    #[default]
    Guitarra,
    Abierto,
    Brillante,
    Rockero,
    Moderno,
    Bajo,
    BajoPegada,
    BajoRedondo,
    Apagado,
}

impl Gabinete {
    pub const GUITARRA: [Self; 5] = [Self::Guitarra, Self::Abierto, Self::Brillante, Self::Rockero, Self::Moderno];
    pub const BAJO: [Self; 3] = [Self::Bajo, Self::BajoPegada, Self::BajoRedondo];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Guitarra => "Clásico",
            Self::Abierto => "Abierto",
            Self::Brillante => "Brillante",
            Self::Rockero => "Rockero",
            Self::Moderno => "Moderno",
            Self::Bajo => "Bajo clásico",
            Self::BajoPegada => "Con pegada",
            Self::BajoRedondo => "Redondo",
            Self::Apagado => "Off",
        }
    }

    pub fn bocinas(self) -> (usize, u8) {
        match self {
            Self::Guitarra | Self::Abierto => (1, 12),
            Self::Brillante => (2, 12),
            Self::Rockero | Self::Moderno => (4, 12),
            Self::Bajo => (2, 10),
            Self::BajoPegada => (4, 10),
            Self::BajoRedondo => (1, 15),
            Self::Apagado => (0, 0),
        }
    }

    pub fn es_bajo(self) -> bool {
        Self::BAJO.contains(&self)
    }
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
                tipos: &[],
                descripcion: "Nivel bajo el cual se cierra; más alto calla más ruido pero puede cortar notas suaves",
            },
            ParamSpec {
                clave: "release_ms",
                nombre: "Liberación",
                min: 10.0,
                max: 500.0,
                defecto: 150.0,
                discreto: false,
                tipos: &[],
                descripcion: "Qué tan lento se cierra; corto es seco y preciso, largo deja apagarse las notas",
            },
            ParamSpec {
                clave: "antisiseo",
                nombre: "Antisiseo",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Quita el siseo en notas suaves sin opacar las fuertes; 0 apagado, 1 máximo",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Octavador,
        nombre: "Octavador",
        descripcion: "Suma voces más graves o más agudas que tu nota. Mono es gordo y sintetizado, Poli aguanta acordes",
        params: &[
            ParamSpec {
                clave: "tipo",
                nombre: "Tipo",
                min: 0.0,
                max: 1.0,
                defecto: 0.0,
                discreto: true,
                tipos: &[],
                descripcion: "0 Mono sigue una nota y suena sintetizado, 1 Poli aguanta acordes",
            },
            ParamSpec {
                clave: "intervalo_1",
                nombre: "Voz 1",
                min: -24.0,
                max: 24.0,
                defecto: -12.0,
                discreto: false,
                tipos: &[],
                descripcion: "Semitonos de la primera voz, -12 es octava abajo y 7 quinta arriba",
            },
            ParamSpec {
                clave: "nivel_1",
                nombre: "Nivel 1",
                min: 0.0,
                max: 1.0,
                defecto: 0.7,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de la primera voz",
            },
            ParamSpec {
                clave: "intervalo_2",
                nombre: "Voz 2",
                min: -24.0,
                max: 24.0,
                defecto: 12.0,
                discreto: false,
                tipos: &[],
                descripcion: "Semitonos de la segunda voz, 12 es octava arriba",
            },
            ParamSpec {
                clave: "nivel_2",
                nombre: "Nivel 2",
                min: 0.0,
                max: 1.0,
                defecto: 0.0,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de la segunda voz",
            },
            ParamSpec {
                clave: "directo",
                nombre: "Original",
                min: 0.0,
                max: 1.0,
                defecto: 1.0,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de la señal original",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Overdrive,
        nombre: "Overdrive",
        descripcion: "Saturación en seis tipos, de un boost casi limpio a un fuzz o un metal apretado",
        params: &[
            ParamSpec {
                clave: "ganancia_db",
                nombre: "Ganancia",
                min: 0.0,
                max: 45.0,
                defecto: 18.0,
                discreto: false,
                tipos: &[],
                descripcion: "Cantidad de saturación; 0-10 es un boost limpio, 15-25 overdrive, 30-45 distorsión pesada",
            },
            ParamSpec {
                clave: "tono",
                nombre: "Tono",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Brillo; bajo es oscuro y redondo, alto es brillante y agresivo",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 1.0,
                discreto: false,
                tipos: &[],
                descripcion: "Proporción de señal saturada; 1 es todo saturado, valores bajos mezclan con el limpio",
            },
            ParamSpec {
                clave: "modo",
                nombre: "Tipo",
                min: 0.0,
                max: 5.0,
                defecto: 1.0,
                discreto: true,
                tipos: &[],
                descripcion: "0 boost casi limpio, 1 overdrive cálido, 2 crunch de ampli, 3 distorsión, 4 fuzz, 5 metal apretado",
            },
            ParamSpec {
                clave: "graves_db",
                nombre: "Graves",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                tipos: &[],
                descripcion: "Cuerpo en graves después de saturar, 0 lo deja igual",
            },
            ParamSpec {
                clave: "medios_db",
                nombre: "Medios",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                tipos: &[],
                descripcion: "Presencia en medios después de saturar, 0 lo deja igual",
            },
            ParamSpec {
                clave: "nivel_db",
                nombre: "Nivel",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de salida del pedal",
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
                tipos: &[],
                descripcion: "Nivel a partir del cual comprime; más bajo comprime más",
            },
            ParamSpec {
                clave: "ratio",
                nombre: "Ratio",
                min: 1.0,
                max: 20.0,
                defecto: 4.0,
                discreto: false,
                tipos: &[],
                descripcion: "Fuerza de la compresión; 2-3 sutil, 4-6 notable, más de 10 aplasta la dinámica",
            },
            ParamSpec {
                clave: "ataque_ms",
                nombre: "Ataque",
                min: 0.5,
                max: 100.0,
                defecto: 10.0,
                discreto: false,
                tipos: &[],
                descripcion: "Qué tan rápido reacciona; lento deja pasar el golpe de la púa, rápido lo aplana",
            },
            ParamSpec {
                clave: "release_ms",
                nombre: "Liberación",
                min: 20.0,
                max: 1000.0,
                defecto: 120.0,
                discreto: false,
                tipos: &[],
                descripcion: "Qué tan rápido suelta; largo da más sustain",
            },
            ParamSpec {
                clave: "ganancia_db",
                nombre: "Ganancia",
                min: 0.0,
                max: 24.0,
                defecto: 4.0,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de salida para compensar lo que se comprimió",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 1.0,
                discreto: false,
                tipos: &[],
                descripcion: "Proporción de señal comprimida; 1 es toda comprimida, valores bajos recuperan la dinámica original",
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
                tipos: &[],
                descripcion: "Cuerpo y calidez; subirlo engorda el sonido, bajarlo lo aclara",
            },
            ParamSpec {
                clave: "medios_db",
                nombre: "Medios",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                tipos: &[],
                descripcion: "Presencia; subirlo hace que la guitarra resalte, bajarlo da un sonido hueco y moderno",
            },
            ParamSpec {
                clave: "agudos_db",
                nombre: "Agudos",
                min: -12.0,
                max: 12.0,
                defecto: 0.0,
                discreto: false,
                tipos: &[],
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
                tipos: &[],
                descripcion: "Rapidez de la ondulación; lento es etéreo, rápido es tipo vibrato",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Intensidad de la ondulación; alto suena desafinado y acuático",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Cantidad de efecto; 0.5 es el chorus clásico",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Flanger,
        nombre: "Flanger",
        descripcion: "Barrido metálico tipo jet que sube y baja",
        params: &[
            ParamSpec {
                clave: "velocidad_hz",
                nombre: "Velocidad",
                min: 0.05,
                max: 5.0,
                defecto: 0.3,
                discreto: false,
                tipos: &[],
                descripcion: "Rapidez del barrido, lento es un jet y rápido es agitado",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.7,
                discreto: false,
                tipos: &[],
                descripcion: "Amplitud del barrido",
            },
            ParamSpec {
                clave: "realimentacion",
                nombre: "Realimentación",
                min: 0.0,
                max: 0.9,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Cuánto se repite el barrido, alto suena metálico",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Cantidad de efecto",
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
                tipos: &[],
                descripcion: "Rapidez del barrido; lento es hipnótico, rápido es agitado",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.7,
                discreto: false,
                tipos: &[],
                descripcion: "Amplitud del barrido",
            },
            ParamSpec {
                clave: "realimentacion",
                nombre: "Realimentación",
                min: 0.0,
                max: 0.9,
                defecto: 0.4,
                discreto: false,
                tipos: &[],
                descripcion: "Resonancia; alto da un silbido intenso y más psicodélico",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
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
                tipos: &[],
                descripcion: "Pulsaciones por segundo; 3-6 es el clásico surf",
            },
            ParamSpec {
                clave: "profundidad",
                nombre: "Profundidad",
                min: 0.0,
                max: 1.0,
                defecto: 0.6,
                discreto: false,
                tipos: &[],
                descripcion: "Qué tanto baja el volumen; 1 llega al silencio en cada pulso",
            },
            ParamSpec {
                clave: "forma",
                nombre: "Forma",
                min: 0.0,
                max: 1.0,
                defecto: 0.0,
                discreto: true,
                tipos: &[],
                descripcion: "0 es onda suave (seno), 1 es entrecortado (cuadrada)",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Doblador,
        nombre: "Doblador",
        descripcion: "Suena como dos guitarras tocando lo mismo, una a cada lado",
        params: &[
            ParamSpec {
                clave: "apertura",
                nombre: "Apertura",
                min: 0.0,
                max: 1.0,
                defecto: 0.9,
                discreto: false,
                tipos: &[],
                descripcion: "Qué tan separadas están las dos guitarras, 0 las junta al centro",
            },
            ParamSpec {
                clave: "soltura",
                nombre: "Soltura",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[],
                descripcion: "Qué tanto se despega la segunda guitarra en tiempo y afinación",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.9,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de la segunda guitarra",
            },
        ],
    },
    PedalSpec {
        id: PedalId::Delay,
        nombre: "Delay",
        descripcion: "Repeticiones del sonido; de un eco corto a paisajes largos",
        params: &[
            ParamSpec {
                clave: "tipo",
                nombre: "Tipo",
                min: 0.0,
                max: 3.0,
                defecto: 0.0,
                discreto: true,
                tipos: &[],
                descripcion: "0 digital limpio, 1 cinta oscura que ondula, 2 reversa, 3 modulado con chorus",
            },
            ParamSpec {
                clave: "tiempo_ms",
                nombre: "Tiempo",
                min: 50.0,
                max: 1500.0,
                defecto: 350.0,
                discreto: false,
                tipos: &[],
                descripcion: "Separación entre repeticiones; 80-150 es slapback, 300-600 ambiental",
            },
            ParamSpec {
                clave: "realimentacion",
                nombre: "Repeticiones",
                min: 0.0,
                max: 0.95,
                defecto: 0.4,
                discreto: false,
                tipos: &[],
                descripcion: "Cuántas repeticiones; alto deja colas largas que se acumulan",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.35,
                discreto: false,
                tipos: &[],
                descripcion: "Volumen de las repeticiones",
            },
            ParamSpec {
                clave: "ping_pong",
                nombre: "Ping-pong",
                min: 0.0,
                max: 1.0,
                defecto: 0.0,
                discreto: true,
                tipos: &[],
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
                clave: "tipo",
                nombre: "Tipo",
                min: 0.0,
                max: 4.0,
                defecto: 0.0,
                discreto: true,
                tipos: &[],
                descripcion: "0 sala, 1 placa brillante, 2 resorte de surf, 3 shimmer que sube una octava, 4 modulada con chorus",
            },
            ParamSpec {
                clave: "tamano",
                nombre: "Tamaño",
                min: 0.0,
                max: 1.0,
                defecto: 0.6,
                discreto: false,
                tipos: &[],
                descripcion: "Tamaño del espacio; bajo es un cuarto chico, alto es una catedral",
            },
            ParamSpec {
                clave: "amortiguacion",
                nombre: "Amortiguación",
                min: 0.0,
                max: 1.0,
                defecto: 0.4,
                discreto: false,
                tipos: &[],
                descripcion: "Absorción de agudos; alto suena cálido y oscuro, bajo brillante",
            },
            ParamSpec {
                clave: "mezcla",
                nombre: "Mezcla",
                min: 0.0,
                max: 1.0,
                defecto: 0.3,
                discreto: false,
                tipos: &[],
                descripcion: "Cantidad de ambiente; arriba de 0.5 suena lejano y etéreo",
            },
            ParamSpec {
                clave: "brillo",
                nombre: "Brillo",
                min: 0.0,
                max: 1.0,
                defecto: 0.5,
                discreto: false,
                tipos: &[3],
                descripcion: "Cuánto sube la cola a la octava",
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

pub fn opciones(id: PedalId, clave: &str) -> &'static [&'static str] {
    match (id, clave) {
        (_, "modo") => &["Boost", "Overdrive", "Crunch", "Distorsión", "Fuzz", "Metal"],
        (_, "forma") => &["Seno", "Cuadrada"],
        (_, "ping_pong") => &["No", "Sí"],
        (PedalId::Octavador, "tipo") => &["Mono", "Poli"],
        (PedalId::Delay, "tipo") => &["Digital", "Cinta", "Reversa", "Modulado"],
        (PedalId::Reverb, "tipo") => &["Sala", "Placa", "Resorte", "Shimmer", "Modulada"],
        _ => &[],
    }
}

pub fn pedal_de(param: &ParamSpec) -> PedalId {
    catalogo()
        .iter()
        .find(|p| p.params.iter().any(|q| std::ptr::eq(q, param)))
        .map_or(PedalId::Puerta, |p| p.id)
}

pub fn aplica(param: &ParamSpec, tipo: f32) -> bool {
    param.tipos.is_empty() || param.tipos.contains(&(tipo.round().max(0.0) as u8))
}

pub fn tipo_actual(id: PedalId, valores: &BTreeMap<String, f32>) -> f32 {
    let clave = if id == PedalId::Overdrive { "modo" } else { "tipo" };
    let defecto = spec(id).params.iter().find(|p| p.clave == clave).map_or(0.0, |p| p.defecto);
    valores.get(clave).copied().unwrap_or(defecto)
}

pub fn preparar_preset(preset: &mut Preset) {
    if preset.version < 2 {
        if let Some(modo) = preset.pedales.get_mut(&PedalId::Overdrive).and_then(|c| c.valores.get_mut("modo")) {
            if modo.round() == 2.0 {
                *modo = 5.0;
            }
        }
    }
    preset.nombre = nombre_corto(&preset.nombre);
    preset.version = preset.version.max(VERSION_PRESET);
    validar(&mut preset.pedales);
}

pub fn formatear_valor(spec: &ParamSpec, valor: f32) -> String {
    let clave = spec.clave;
    if clave.starts_with("intervalo") {
        return formatear_intervalo(valor.round() as i32);
    }
    if let Some(nombre) = opciones(pedal_de(spec), clave).get(valor.round().max(0.0) as usize) {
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

fn formatear_intervalo(n: i32) -> String {
    if n == 0 {
        return "0 unísono".to_string();
    }
    let nombre = match (n.abs(), n.abs() % 12) {
        (12, _) => "octava ",
        (24, _) => "2 octavas ",
        (_, 3) => "3ª menor ",
        (_, 4) => "3ª mayor ",
        (_, 5) => "cuarta ",
        (_, 7) => "quinta ",
        (_, 8) => "6ª menor ",
        (_, 9) => "6ª mayor ",
        _ => "",
    };
    format!("{n:+} {nombre}").trim_end().to_string()
}

pub fn nombre_libre(base: &str, existentes: &[Preset]) -> String {
    let usado = |n: &str| existentes.iter().any(|p| p.nombre.trim().to_lowercase() == n.to_lowercase());
    if !usado(base) {
        return base.to_string();
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !usado(n)).unwrap_or_else(|| base.to_string())
}

pub fn preset_nuevo(nombre: String, id: String, creado: String) -> Preset {
    let pedales = catalogo()
        .iter()
        .map(|spec| {
            let valores = spec.params.iter().map(|p| (p.clave.to_string(), p.defecto)).collect();
            (spec.id, PedalConfig { activo: spec.id == PedalId::Puerta, valores })
        })
        .collect();
    Preset {
        version: VERSION_PRESET,
        id,
        nombre,
        descripcion: "Hecho a mano".to_string(),
        peticion_original: String::new(),
        creado,
        pedales,
        gabinete: Default::default(),
    }
}

pub fn es_hecho_a_mano(preset: &Preset) -> bool {
    preset.peticion_original.trim().is_empty()
}

pub fn nombre_corto(nombre: &str) -> String {
    nombre.trim().chars().take(NOMBRE_MAXIMO).collect::<String>().trim_end().to_string()
}

fn reservado_en_windows(nombre: &str) -> bool {
    let puerto = nombre.strip_prefix("com").or(nombre.strip_prefix("lpt"));
    matches!(nombre, "con" | "prn" | "aux" | "nul") || puerto.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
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
    } else if reservado_en_windows(&salida) {
        format!("preset-{salida}")
    } else {
        salida
    }
}

pub fn leer_preset(ruta: &Path) -> Result<Preset, String> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let mut preset: Preset = serde_json::from_str(&texto).map_err(|e| format!("{}: {e}", ruta.display()))?;
    if preset.version > VERSION_PRESET {
        return Err(format!("{}: es de una versión más nueva de Musa", ruta.display()));
    }
    preparar_preset(&mut preset);
    Ok(preset)
}

fn id_de_copia(carpeta: &Path, id: &str) -> String {
    format!("{id}-{}", carpeta.file_name().unwrap_or_default().to_string_lossy())
}

pub fn es_ajena(carpeta: &Path, preset: &Preset) -> bool {
    let ruta = carpeta.join("preset.json");
    ruta.exists() && !leer_preset(&ruta).is_ok_and(|otro| otro.id == preset.id || id_de_copia(carpeta, &otro.id) == preset.id)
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
    presets.sort_by(|a, b| (&a.1.creado, &a.1.id, &a.0).cmp(&(&b.1.creado, &b.1.id, &b.0)));
    let mut vistos = std::collections::BTreeSet::new();
    for (carpeta, preset) in &mut presets {
        if !vistos.insert(preset.id.clone()) {
            preset.id = id_de_copia(carpeta, &preset.id);
        }
    }
    presets
}

pub fn escribir_preset_atomico(dir_preset: &Path, preset: &Preset) -> std::io::Result<()> {
    std::fs::create_dir_all(dir_preset)?;
    static TURNO: AtomicU32 = AtomicU32::new(0);
    let turno = TURNO.fetch_add(1, Ordering::Relaxed);
    let temporal = dir_preset.join(format!("preset.json.{}-{turno}.tmp", std::process::id()));
    let json = serde_json::to_string_pretty(preset).map_err(std::io::Error::other)?;
    let escrito = std::fs::write(&temporal, json).and_then(|_| std::fs::rename(&temporal, dir_preset.join("preset.json")));
    if escrito.is_err() {
        let _ = std::fs::remove_file(&temporal);
    }
    escrito
}
