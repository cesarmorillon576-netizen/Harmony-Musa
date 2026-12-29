use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::ollama::{self, agente};
use crate::ErrorFlujo;

const URL_OLLAMA: &str = "http://127.0.0.1:11434";
const ESPERA_DETECTAR: Duration = Duration::from_secs(2);
const ESPERA_RESPUESTA: Duration = Duration::from_secs(600);
const RESPUESTA_LISTA_MAXIMA: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocolo {
    Ollama,
    Chat,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Conexion {
    pub protocolo: Protocolo,
    pub url: String,
    pub modelo: String,
    pub clave: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IaLocal {
    pub nombre: &'static str,
    pub protocolo: Protocolo,
    pub url: String,
    pub modelos: Vec<String>,
}

pub fn detectar() -> Vec<IaLocal> {
    let chat = |nombre, url: &str| {
        let modelos = modelos(url, None, ESPERA_DETECTAR).ok()?;
        Some(IaLocal { nombre, protocolo: Protocolo::Chat, url: url.into(), modelos })
    };
    [
        detectar_ollama(),
        chat("LM Studio", "http://127.0.0.1:1234/v1"),
        chat("llama.cpp", "http://127.0.0.1:8080/v1"),
    ]
    .into_iter()
    .flatten()
    .filter(|ia| !ia.modelos.is_empty())
    .collect()
}

fn detectar_ollama() -> Option<IaLocal> {
    let encendido = agente(ESPERA_DETECTAR)
        .get(&format!("{URL_OLLAMA}/api/tags"))
        .call()
        .ok()
        .and_then(|r| r.into_json::<Value>().ok())
        .map(|v| nombres(&v["models"], "name"));
    let modelos = match encendido {
        Some(modelos) => modelos,
        None => {
            comando_ollama()?;
            modelos_en_disco(&carpeta_de_modelos())
        }
    };
    Some(IaLocal { nombre: "Ollama", protocolo: Protocolo::Ollama, url: URL_OLLAMA.into(), modelos })
}

fn comando_ollama() -> Option<String> {
    let ruta = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&ruta)
        .chain(["/usr/local/bin", "/usr/bin", "/opt/homebrew/bin", "/Applications/Ollama.app/Contents/Resources"].map(PathBuf::from))
        .map(|carpeta| carpeta.join(format!("ollama{}", std::env::consts::EXE_SUFFIX)))
        .find(|p| p.is_file())
        .map(|p| if cfg!(windows) { format!("\"{}\" serve", p.display()) } else { format!("'{}' serve", p.display()) })
}

fn carpeta_de_modelos() -> PathBuf {
    std::env::var_os("OLLAMA_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".ollama/models"))
}

fn modelos_en_disco(carpeta: &Path) -> Vec<String> {
    let raiz = carpeta.join("manifests");
    let hijos = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir).map(|l| l.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    };
    let mut lista: Vec<String> = hijos(&raiz)
        .iter()
        .flat_map(|p| hijos(p))
        .flat_map(|p| hijos(&p))
        .flat_map(|p| hijos(&p))
        .filter(|p| p.is_file())
        .filter_map(|p| {
            let partes: Vec<&str> = p.strip_prefix(&raiz).ok()?.iter().filter_map(|x| x.to_str()).collect();
            let [servidor, grupo, modelo, etiqueta] = partes[..] else { return None };
            Some(match (servidor, grupo) {
                ("registry.ollama.ai", "library") => format!("{modelo}:{etiqueta}"),
                ("registry.ollama.ai", _) => format!("{grupo}/{modelo}:{etiqueta}"),
                _ => format!("{servidor}/{grupo}/{modelo}:{etiqueta}"),
            })
        })
        .filter(|m| sirve_para_escribir(m))
        .collect();
    lista.sort();
    lista
}

fn sirve_para_escribir(modelo: &str) -> bool {
    let m = modelo.to_lowercase();
    ![
        "embed", "whisper", "tts", "dall-e", "imagen", "moderation", "rerank", "-image", "nano-banana", "veo-", "lyria", "sora", "-audio", "-live", "realtime", "transcribe",
        "robotics", "computer-use", "deep-research", "antigravity", "aqa",
    ]
    .iter().any(|x| m.contains(x))
}

fn nombres(lista: &Value, campo: &str) -> Vec<String> {
    let mut nombres: Vec<String> = lista
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m[campo].as_str())
        .map(|m| m.trim_start_matches("models/").to_string())
        .filter(|m| sirve_para_escribir(m))
        .collect();
    nombres.sort();
    nombres
}

fn es_local(url: &str) -> bool {
    let resto = url.strip_prefix("http://").unwrap_or(url);
    let servidor = resto.split('/').next().unwrap_or_default();
    let servidor = servidor.rsplit_once(':').map_or(servidor, |(s, _)| s);
    matches!(servidor, "127.0.0.1" | "localhost" | "[::1]")
}

fn autorizar(peticion: ureq::Request, url: &str, clave: Option<&str>) -> Result<ureq::Request, ErrorFlujo> {
    match clave.map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(peticion),
        Some(_) if !url.starts_with("https://") && !es_local(url) => Err(ErrorFlujo::ClaveInsegura),
        Some(clave) => Ok(peticion.set("Authorization", &format!("Bearer {clave}"))),
    }
}

fn traducir(error: ureq::Error) -> ErrorFlujo {
    match error {
        ureq::Error::Status(401 | 403, _) => ErrorFlujo::ClaveRechazada,
        ureq::Error::Status(404, _) => ErrorFlujo::ModeloDesconocido,
        ureq::Error::Status(402 | 429, _) => ErrorFlujo::SinSaldo,
        ureq::Error::Status(codigo, _) => ErrorFlujo::Otro(format!("El servicio respondió {codigo}")),
        ureq::Error::Transport(t) if t.to_string().contains("timed out") => ErrorFlujo::Tiempo,
        ureq::Error::Transport(_) => ErrorFlujo::SinConexion,
    }
}

fn modelos(url: &str, clave: Option<&str>, espera: Duration) -> Result<Vec<String>, ErrorFlujo> {
    let ruta = format!("{}/models", url.trim_end_matches('/'));
    let respuesta: Value = autorizar(agente(espera).get(&ruta), url, clave)?
        .call()
        .map_err(traducir)?
        .into_json()
        .map_err(|_| ErrorFlujo::Otro("Respuesta ilegible".into()))?;
    Ok(nombres(&respuesta["data"], "id"))
}

pub fn modelos_con_clave(url: &str, clave: &str) -> Result<Vec<String>, ErrorFlujo> {
    modelos(url, Some(clave), RESPUESTA_LISTA_MAXIMA)
}

fn cuerpo_chat(modelo: &str, sistema: &str, usuario: &str, esquema: Option<&Value>) -> Value {
    let mut cuerpo = json!({
        "model": modelo,
        "messages": [
            { "role": "system", "content": sistema },
            { "role": "user", "content": usuario }
        ]
    });
    if let Some(esquema) = esquema {
        cuerpo["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": "respuesta", "strict": true, "schema": esquema }
        });
    }
    cuerpo
}

fn extraer_json(texto: &str) -> Option<Value> {
    let desde = texto.rfind("</think>").map_or(0, |i| i + 8);
    let resto = &texto[desde..];
    serde_json::from_str(resto.get(resto.find('{')?..=resto.rfind('}')?)?).ok()
}

fn chat(con: &Conexion, sistema: &str, usuario: &str, esquema: &Value) -> Result<Value, ErrorFlujo> {
    let ruta = format!("{}/chat/completions", con.url.trim_end_matches('/'));
    let enviar = |esquema: Option<&Value>| {
        let peticion = autorizar(agente(ESPERA_RESPUESTA).post(&ruta), &con.url, con.clave.as_deref())?;
        Ok::<_, ErrorFlujo>(peticion.send_json(cuerpo_chat(&con.modelo, sistema, usuario, esquema)))
    };
    let respuesta = match enviar(Some(esquema))? {
        Err(ureq::Error::Status(400 | 422, _)) => enviar(None)?,
        otra => otra,
    };
    let cuerpo: Value = respuesta
        .map_err(traducir)?
        .into_json()
        .map_err(|_| ErrorFlujo::Otro("Respuesta ilegible".into()))?;
    cuerpo["choices"][0]["message"]["content"]
        .as_str()
        .and_then(extraer_json)
        .ok_or_else(|| ErrorFlujo::Otro("El modelo no siguió las instrucciones".into()))
}

pub fn preguntar(con: &Conexion, sistema: &str, usuario: &str, esquema: &Value) -> Result<Value, ErrorFlujo> {
    match con.protocolo {
        Protocolo::Chat => chat(con, sistema, usuario, esquema),
        Protocolo::Ollama => ollama::pedir(
            &con.url,
            comando_ollama().as_deref(),
            &ollama::peticion(&con.modelo, sistema, usuario, esquema),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    use super::*;

    fn servidor(respuestas: Vec<(u16, String)>) -> (String, mpsc::Receiver<String>) {
        let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", oyente.local_addr().unwrap());
        let (envia, recibe) = mpsc::channel();
        std::thread::spawn(move || {
            for (codigo, cuerpo) in respuestas {
                let (mut s, _) = oyente.accept().unwrap();
                let mut leido = Vec::new();
                let mut trozo = [0; 4096];
                loop {
                    let n = s.read(&mut trozo).unwrap();
                    leido.extend_from_slice(&trozo[..n]);
                    let texto = String::from_utf8_lossy(&leido).to_string();
                    let largo = texto.to_lowercase().split("content-length: ").nth(1).and_then(|r| r.split("\r\n").next()?.parse().ok()).unwrap_or(0);
                    if n == 0 || texto.split_once("\r\n\r\n").is_some_and(|(_, c)| c.len() >= largo) {
                        break;
                    }
                }
                envia.send(String::from_utf8_lossy(&leido).to_string()).unwrap();
                write!(s, "HTTP/1.1 {codigo} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}", cuerpo.len()).unwrap();
            }
        });
        (url, recibe)
    }

    fn conexion(url: &str, clave: Option<&str>) -> Conexion {
        Conexion { protocolo: Protocolo::Chat, url: url.into(), modelo: "m".into(), clave: clave.map(Into::into) }
    }

    fn respuesta(texto: &str) -> String {
        json!({ "choices": [{ "message": { "content": texto } }] }).to_string()
    }

    #[test]
    fn pregunta_con_clave_y_esquema() {
        let (url, recibe) = servidor(vec![(200, respuesta("{\"a\": 1}"))]);
        let r = preguntar(&conexion(&url, Some(" secreta\n")), "s", "u", &json!({"type": "object"})).unwrap();
        assert_eq!(r["a"], 1);
        let pedido = recibe.recv().unwrap();
        assert!(pedido.starts_with("POST /v1/chat/completions"));
        assert!(pedido.contains("Bearer secreta\r\n"));
        assert!(pedido.contains("json_schema"));
    }

    #[test]
    fn si_no_acepta_esquema_pregunta_sin_el() {
        let (url, recibe) = servidor(vec![(400, "{}".into()), (200, respuesta("Claro:\n```json\n{\"a\": 2}\n```"))]);
        assert_eq!(preguntar(&conexion(&url, None), "s", "u", &json!({})).unwrap()["a"], 2);
        assert!(recibe.recv().unwrap().contains("response_format"));
        assert!(!recibe.recv().unwrap().contains("response_format"));
    }

    #[test]
    fn los_errores_se_entienden_y_no_repiten_la_clave() {
        for (codigo, texto) in [(401, "La clave no funciona"), (404, "Ese modelo no existe"), (429, "Sin saldo o demasiadas peticiones"), (500, "El servicio respondió 500")] {
            let (url, _recibe) = servidor(vec![(codigo, "clave secreta".into())]);
            let error = preguntar(&conexion(&url, Some("secreta")), "s", "u", &json!({})).unwrap_err();
            assert_eq!(error.to_string(), texto);
        }
    }

    #[test]
    fn la_clave_nunca_viaja_sin_cifrar() {
        for url in ["http://ejemplo.com/v1", "http://localhost.ejemplo.com/v1", "http://127.0.0.1@ejemplo.com/v1"] {
            assert!(matches!(modelos_con_clave(url, "x"), Err(ErrorFlujo::ClaveInsegura)), "{url}");
        }
        assert!(es_local("http://localhost:1234/v1") && es_local("http://127.0.0.1:80"));
    }

    #[test]
    fn lista_modelos_utiles() {
        let datos = json!({ "data": [{ "id": "models/gemini-x" }, { "id": "text-embedding-3" }, { "id": "models/gemini-x-image" }, { "id": "antigravity-preview" }, { "id": "a" }] }).to_string();
        let (url, _recibe) = servidor(vec![(200, datos)]);
        assert_eq!(modelos_con_clave(&url, "k").unwrap(), ["a", "gemini-x"]);
    }

    #[test]
    fn json_con_pensamiento_o_adornos() {
        assert_eq!(extraer_json("<think>{mmm}</think> {\"a\":1} listo").unwrap()["a"], 1);
        assert!(extraer_json("no sé").is_none());
        assert!(extraer_json("} {").is_none());
    }

    #[test]
    fn encuentra_modelos_de_ollama_apagado() {
        let dir = std::env::temp_dir().join(format!("musa-manifiestos-{}", std::process::id()));
        for ruta in ["registry.ollama.ai/library/qwen/4b", "registry.ollama.ai/ana/mio/latest", "hf.co/Liquid/LFM3-GGUF/Q4_0", "registry.ollama.ai/library/nomic-embed-text/latest"] {
            let archivo = dir.join("manifests").join(ruta);
            std::fs::create_dir_all(archivo.parent().unwrap()).unwrap();
            std::fs::write(archivo, "{}").unwrap();
        }
        let lista = modelos_en_disco(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(lista, ["ana/mio:latest", "hf.co/Liquid/LFM3-GGUF:Q4_0", "qwen:4b"]);
        assert!(modelos_en_disco(&dir).is_empty());
    }

    #[test]
    #[ignore]
    fn detecta_lo_que_hay() {
        println!("{:#?}", detectar());
    }
}
