use std::net::TcpListener;
use std::thread::sleep;
use std::time::{Duration, Instant};

use base64::Engine;
use image::RgbImage;
use serde_json::{json, Value};

use crate::proceso::ProcesoHijo;
use crate::{Config, ErrorFlujo};

const ESPERA_ARRANQUE: Duration = Duration::from_secs(180);
const ESPERA_IMAGEN: Duration = Duration::from_secs(600);

fn url(cfg: &Config, ruta: &str) -> String {
    format!("http://127.0.0.1:{}{ruta}", cfg.fastsd_puerto)
}

fn esperar_listo(cfg: &Config, proceso: &mut ProcesoHijo) -> Result<(), ErrorFlujo> {
    let agente = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(2))
        .build();
    let inicio = Instant::now();
    while inicio.elapsed() < ESPERA_ARRANQUE {
        if !proceso.sigue_vivo() {
            return Err(ErrorFlujo::FastsdMurio);
        }
        if agente.get(&url(cfg, "/api/info")).call().is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(500));
    }
    Err(ErrorFlujo::Tiempo)
}

pub fn peticion_imagen(cfg: &Config, prompt: &str) -> Value {
    json!({
        "prompt": prompt,
        "negative_prompt": "text, letters, watermark, blurry",
        "use_openvino": true,
        "openvino_lcm_model_id": cfg.fastsd_modelo,
        "use_tiny_auto_encoder": true,
        "inference_steps": 1,
        "image_width": 512,
        "image_height": 512,
        "use_seed": false
    })
}

pub fn generar_imagen(cfg: &Config, prompt: &str) -> Result<RgbImage, ErrorFlujo> {
    if TcpListener::bind(("127.0.0.1", cfg.fastsd_puerto)).is_err() {
        return Err(ErrorFlujo::PuertoOcupado(cfg.fastsd_puerto));
    }
    let comando = format!("{} --port {}", cfg.fastsd_comando, cfg.fastsd_puerto);
    let mut proceso = ProcesoHijo::lanzar(&comando, &cfg.fastsd_dir)?;
    esperar_listo(cfg, &mut proceso)?;

    let respuesta = ureq::AgentBuilder::new()
        .timeout(ESPERA_IMAGEN)
        .build()
        .post(&url(cfg, "/api/generate"))
        .send_json(peticion_imagen(cfg, prompt));
    let cuerpo: Value = match respuesta {
        Ok(r) => r
            .into_json()
            .map_err(|e| ErrorFlujo::Otro(format!("respuesta de FastSD ilegible: {e}")))?,
        Err(_) if !proceso.sigue_vivo() => return Err(ErrorFlujo::FastsdMurio),
        Err(e) => return Err(ErrorFlujo::Otro(format!("FastSD: {e}"))),
    };
    let Some(codificada) = cuerpo["images"].get(0).and_then(Value::as_str) else {
        let error = cuerpo["error"].as_str().unwrap_or("sin imagen");
        return Err(ErrorFlujo::Otro(format!(
            "FastSD no generó imagen: {error}"
        )));
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(codificada)
        .map_err(|e| ErrorFlujo::Otro(format!("imagen mal codificada: {e}")))?;
    let imagen = image::load_from_memory(&bytes)
        .map_err(|e| ErrorFlujo::Otro(format!("imagen ilegible: {e}")))?;
    Ok(imagen.to_rgb8())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;
    use crate::pruebas::config;

    #[test]
    fn puerto_ocupado_da_error() {
        let ocupante = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut cfg = config();
        cfg.fastsd_puerto = ocupante.local_addr().unwrap().port();
        cfg.fastsd_comando = "touch /tmp/ia-flujo-no-debio-lanzarse".into();
        let _ = std::fs::remove_file("/tmp/ia-flujo-no-debio-lanzarse");
        let r = generar_imagen(&cfg, "prueba");
        assert!(matches!(r, Err(ErrorFlujo::PuertoOcupado(_))), "{r:?}");
        assert!(!std::path::Path::new("/tmp/ia-flujo-no-debio-lanzarse").exists());
    }

    #[test]
    fn fastsd_que_muere_da_error() {
        let mut cfg = config();
        cfg.fastsd_dir = std::env::temp_dir();
        cfg.fastsd_puerto = 18_765;
        cfg.fastsd_comando = "sh -c 'exit 1'".into();
        let r = generar_imagen(&cfg, "prueba");
        assert!(matches!(r, Err(ErrorFlujo::FastsdMurio)), "{r:?}");
    }

    #[test]
    #[ignore]
    fn fastsd_genera_512() {
        let imagen =
            generar_imagen(&config(), "greek amphora, gold, stars, icon, centered").unwrap();
        assert_eq!(imagen.dimensions(), (512, 512));
        let vivos = std::process::Command::new("pgrep")
            .args(["-f", "src/app.py --api"])
            .output()
            .unwrap();
        assert!(vivos.stdout.is_empty(), "FastSD quedó vivo");
    }
}
