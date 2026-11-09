use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::proceso::ProcesoHijo;
use crate::{Config, ErrorFlujo};

const CONTEXTO: u32 = 4096;
const HILOS: u32 = 3;
const RESPUESTA_MAXIMA: u32 = 2048;
const ESPERA_ARRANQUE: Duration = Duration::from_secs(20);

fn agente(total: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(1))
        .timeout(total)
        .build()
}

fn url(cfg: &Config, ruta: &str) -> String {
    format!("{}{ruta}", cfg.ollama_url.trim_end_matches('/'))
}

fn responde(cfg: &Config) -> bool {
    agente(Duration::from_secs(2))
        .get(&url(cfg, "/api/version"))
        .call()
        .is_ok()
}

fn asegurar_ollama(cfg: &Config) -> Result<Option<ProcesoHijo>, ErrorFlujo> {
    if responde(cfg) {
        return Ok(None);
    }
    let Some(comando) = &cfg.ollama_comando else {
        return Err(ErrorFlujo::OllamaNoResponde);
    };
    let mut proceso = ProcesoHijo::lanzar(comando, &std::env::temp_dir())?;
    let inicio = Instant::now();
    while inicio.elapsed() < ESPERA_ARRANQUE {
        if responde(cfg) {
            return Ok(Some(proceso));
        }
        if !proceso.sigue_vivo() {
            return if responde(cfg) {
                Ok(None)
            } else {
                Err(ErrorFlujo::OllamaNoResponde)
            };
        }
        sleep(Duration::from_millis(300));
    }
    Err(ErrorFlujo::OllamaNoResponde)
}

pub fn peticion_ollama(cfg: &Config, sistema: &str, usuario: &str, esquema: &Value) -> Value {
    json!({
        "model": cfg.modelo,
        "system": sistema,
        "prompt": usuario,
        "format": esquema,
        "stream": false,
        "think": false,
        "keep_alive": 0,
        "options": { "num_ctx": CONTEXTO, "num_thread": HILOS, "num_predict": RESPUESTA_MAXIMA, "temperature": 0.5 }
    })
}

pub fn llm_json(
    cfg: &Config,
    sistema: &str,
    usuario: &str,
    esquema: &Value,
) -> Result<Value, ErrorFlujo> {
    let _servidor = asegurar_ollama(cfg)?;
    let respuesta = agente(Duration::from_secs(600))
        .post(&url(cfg, "/api/generate"))
        .send_json(peticion_ollama(cfg, sistema, usuario, esquema))
        .map_err(|e| match e {
            ureq::Error::Transport(t) if t.to_string().contains("timed out") => ErrorFlujo::Tiempo,
            ureq::Error::Transport(_) => ErrorFlujo::OllamaNoResponde,
            ureq::Error::Status(codigo, r) => ErrorFlujo::Otro(format!(
                "Ollama respondió {codigo}: {}",
                r.into_string().unwrap_or_default()
            )),
        })?;
    let cuerpo: Value = respuesta
        .into_json()
        .map_err(|e| ErrorFlujo::Otro(format!("respuesta de Ollama ilegible: {e}")))?;
    let texto = cuerpo["response"]
        .as_str()
        .ok_or_else(|| ErrorFlujo::Otro("Ollama no devolvió texto".into()))?;
    serde_json::from_str(texto)
        .map_err(|e| ErrorFlujo::Otro(format!("el modelo no devolvió JSON válido: {e}")))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use serde_json::json;

    use super::*;
    use crate::pruebas::config;

    #[test]
    fn peticion_ollama_correcta() {
        let esquema = json!({"type": "object", "properties": {"x": {"type": "number"}}});
        let p = peticion_ollama(&config(), "eres un pedal", "suena espacial", &esquema);
        assert_eq!(p["model"], "qwen3.5:2b-q4_K_M");
        assert_eq!(p["system"], "eres un pedal");
        assert_eq!(p["prompt"], "suena espacial");
        assert_eq!(p["think"], false);
        assert_eq!(p["keep_alive"], 0);
        assert_eq!(p["stream"], false);
        assert_eq!(p["options"]["num_ctx"], 4096);
        assert_eq!(p["options"]["num_thread"], 3);
        assert_eq!(p["format"], esquema);
    }

    #[test]
    fn ollama_apagado_da_error() {
        let mut cfg = config();
        cfg.ollama_url = "http://127.0.0.1:9".into();
        cfg.ollama_comando = None;
        let inicio = Instant::now();
        let r = llm_json(&cfg, "s", "u", &json!({}));
        assert!(matches!(r, Err(ErrorFlujo::OllamaNoResponde)), "{r:?}");
        assert!(inicio.elapsed().as_secs_f32() < 3.0);
    }

    #[test]
    #[ignore]
    fn llm_devuelve_json_valido() {
        let esquema = json!({
            "type": "object",
            "properties": {"nombre": {"type": "string"}, "brillo": {"type": "number", "minimum": 0, "maximum": 1}},
            "required": ["nombre", "brillo"]
        });
        let r = llm_json(
            &config(),
            "Responde solo con el JSON pedido.",
            "Un sonido espacial",
            &esquema,
        )
        .unwrap();
        assert!(r["nombre"].is_string());
        assert!(r["brillo"].is_number());
    }
}
