use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub mod chat;
#[cfg(target_os = "linux")]
pub mod fastsd;
pub mod ollama;
pub mod proceso;
#[cfg(target_os = "linux")]
pub mod tts;

#[cfg(target_os = "linux")]
pub use fastsd::generar_imagen;
pub use ollama::{llm_json, peticion_ollama};
pub use proceso::ProcesoHijo;
#[cfg(target_os = "linux")]
pub use tts::VozProceso;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub ollama_url: String,
    pub ollama_comando: Option<String>,
    pub modelo: String,
    pub fastsd_dir: PathBuf,
    pub fastsd_comando: String,
    pub fastsd_puerto: u16,
    pub fastsd_modelo: String,
    pub tts: ConfigTts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoVoz {
    Predefinida,
    Clonada,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigTts {
    pub modo: ModoVoz,
    pub comando: String,
    pub comando_clonado: String,
    pub idioma: String,
    pub referencia_wav: Option<PathBuf>,
}

pub trait Voz {
    fn decir(&mut self, texto: &str) -> Result<Vec<f32>, ErrorFlujo>;
}

pub const FRECUENCIA_VOZ: u32 = 24_000;

#[derive(Debug)]
pub enum ErrorFlujo {
    OllamaNoResponde,
    PuertoOcupado(u16),
    FastsdMurio,
    Tiempo,
    ClaveRechazada,
    ModeloDesconocido,
    SinSaldo,
    SinConexion,
    ClaveInsegura,
    Otro(String),
}

impl fmt::Display for ErrorFlujo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorFlujo::OllamaNoResponde => {
                write!(f, "Ollama no responde")
            }
            ErrorFlujo::PuertoOcupado(p) => {
                write!(f, "El puerto {p} ya está en uso; cierra lo que lo ocupa")
            }
            ErrorFlujo::FastsdMurio => write!(f, "FastSD se cerró antes de terminar la imagen"),
            ErrorFlujo::Tiempo => write!(f, "Se agotó el tiempo de espera"),
            ErrorFlujo::ClaveRechazada => write!(f, "La clave no funciona"),
            ErrorFlujo::ModeloDesconocido => write!(f, "Ese modelo no existe"),
            ErrorFlujo::SinSaldo => write!(f, "Sin saldo o demasiadas peticiones"),
            ErrorFlujo::SinConexion => write!(f, "No hay conexión"),
            ErrorFlujo::ClaveInsegura => write!(f, "La dirección debe empezar con https"),
            ErrorFlujo::Otro(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ErrorFlujo {}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;

    pub fn config() -> Config {
        let home = std::env::var("HOME").unwrap_or_default();
        Config {
            ollama_url: "http://127.0.0.1:11434".into(),
            ollama_comando: Some("ollama serve".into()),
            modelo: "qwen3.5:2b-q4_K_M".into(),
            fastsd_dir: PathBuf::from(home).join("Proyectos/fastsdcpu"),
            fastsd_comando: "env/bin/python src/app.py --api".into(),
            fastsd_puerto: 8000,
            fastsd_modelo: "rupeshs/sdxs-512-0.9-openvino".into(),
            tts: ConfigTts {
                modo: ModoVoz::Predefinida,
                comando: "false".into(),
                comando_clonado: "false".into(),
                idioma: "spanish".into(),
                referencia_wav: None,
            },
        }
    }
}
