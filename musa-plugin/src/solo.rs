use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};

pub const CLIENTE: &str = "harmony_musa";

pub fn es_solo() -> bool {
    std::env::var_os("MUSA_SOLO").is_some()
}

pub fn con_motor() -> bool {
    cfg!(feature = "standalone") && es_solo() && (!cfg!(target_os = "linux") || std::env::var_os("MUSA_MOTOR").is_some())
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AjustesSolo {
    pub entrada_db: f32,
    pub salida_db: f32,
    pub preset: i32,
    pub preset_id: Option<String>,
    pub entrada: Option<String>,
    pub salida: Option<String>,
}

impl Default for AjustesSolo {
    fn default() -> Self {
        Self { entrada_db: 0.0, salida_db: 0.0, preset: 0, preset_id: None, entrada: None, salida: None }
    }
}

pub fn carpeta_config() -> PathBuf {
    crate::presets::carpeta_musa("XDG_CONFIG_HOME", ".config")
}

fn archivo() -> PathBuf {
    carpeta_config().join("solo.json")
}

impl AjustesSolo {
    pub fn leer() -> Option<AjustesSolo> {
        let texto = std::fs::read_to_string(archivo()).ok()?;
        serde_json::from_str(&texto).ok()
    }

    pub fn indice(&self, presets: &[musa_catalogo::Preset]) -> i32 {
        self.preset_id
            .as_ref()
            .and_then(|id| presets.iter().position(|p| p.id == *id))
            .map_or(self.preset, |i| i as i32)
    }

    pub fn guardar(&self) {
        let ruta = archivo();
        if let Some(carpeta) = ruta.parent() {
            let _ = std::fs::create_dir_all(carpeta);
        }
        if let Ok(texto) = serde_json::to_string_pretty(self) {
            let temporal = ruta.with_extension("json.tmp");
            if std::fs::write(&temporal, texto).is_ok() {
                let _ = std::fs::rename(temporal, ruta);
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Dispositivo {
    pub nodo: String,
    pub nombre: String,
    pub puertos: Vec<String>,
}

pub fn parsear_puertos(texto: &str) -> Vec<String> {
    texto
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with(char::is_whitespace))
        .map(str::to_string)
        .collect()
}

pub fn nombre_legible(nodo: &str) -> String {
    let Some(corto) = nodo.strip_prefix("alsa_input.").or_else(|| nodo.strip_prefix("alsa_output.")) else {
        return nodo.to_string();
    };
    if corto.contains("hdmi") {
        return "HDMI".to_string();
    }
    if corto.starts_with("pci-") {
        return "Tarjeta de la laptop".to_string();
    }
    match corto.strip_prefix("usb-") {
        Some(resto) => resto[..resto.find("-00").unwrap_or(resto.len())].replace('_', " "),
        None => corto.to_string(),
    }
}

pub fn agrupar(puertos: &[String], captura: bool) -> Vec<Dispositivo> {
    let prefijo = if captura { "capture_" } else { "playback_" };
    let mut lista: Vec<Dispositivo> = Vec::new();
    for puerto in puertos {
        let Some((nodo, canal)) = puerto.rsplit_once(':') else { continue };
        if !canal.starts_with(prefijo) || nodo.starts_with(CLIENTE) || nodo.contains("Midi") || nodo.starts_with("v4l2") {
            continue;
        }
        match lista.iter_mut().find(|d| d.nodo == nodo) {
            Some(d) => d.puertos.push(puerto.clone()),
            None => lista.push(Dispositivo { nodo: nodo.to_string(), nombre: nombre_legible(nodo), puertos: vec![puerto.clone()] }),
        }
    }
    lista
}

pub fn por_defecto(captura: bool) -> Option<String> {
    #[cfg(feature = "standalone")]
    if con_motor() {
        return if captura { None } else { crate::motor::salida_del_sistema() };
    }
    let orden = if captura { "get-default-source" } else { "get-default-sink" };
    let salida = Command::new("pactl").arg(orden).output().ok().filter(|s| s.status.success())?;
    Some(String::from_utf8_lossy(&salida.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

pub fn dispositivos(captura: bool) -> Vec<Dispositivo> {
    let bandera = if captura { "-o" } else { "-i" };
    let texto = Command::new("pw-link").env("LC_ALL", "C")
        .arg(bandera)
        .output()
        .ok()
        .filter(|s| s.status.success())
        .map(|s| String::from_utf8_lossy(&s.stdout).to_string())
        .unwrap_or_default();
    agrupar(&parsear_puertos(&texto), captura)
}

fn pw_link(argumentos: &[&str]) -> Result<(), String> {
    let salida = Command::new("pw-link").env("LC_ALL", "C").args(argumentos).output().map_err(|e| format!("No encuentro pw-link: {e}"))?;
    resultado_pw_link(salida.status.success(), &String::from_utf8_lossy(&salida.stderr))
}

pub fn resultado_pw_link(exito: bool, error: &str) -> Result<(), String> {
    if exito || error.contains("File exists") {
        Ok(())
    } else {
        Err(error.trim().to_string())
    }
}

pub fn enlaces_ajenos(texto: &str, elegidos: &[String]) -> Vec<(String, String)> {
    let salida = format!("{CLIENTE}:output_");
    let mut origen: Option<&str> = None;
    let mut ajenos = Vec::new();
    for linea in texto.lines() {
        match linea.trim_start().strip_prefix("|->") {
            Some(destino) => {
                let destino = destino.trim();
                if let Some(o) = origen.filter(|o| o.starts_with(&salida)) {
                    if !elegidos.iter().any(|e| e == destino) {
                        ajenos.push((o.to_string(), destino.to_string()));
                    }
                }
            }
            None if !linea.starts_with(char::is_whitespace) => origen = Some(linea.trim()),
            None => {}
        }
    }
    ajenos
}

pub fn desconectar_dispositivo(d: &Dispositivo, captura: bool) {
    let _ = enlazar(d, captura, false);
}

pub fn limpiar_salida(elegido: &Dispositivo) {
    let Ok(salida) = Command::new("pw-link").env("LC_ALL", "C").arg("-l").output() else { return };
    for (origen, destino) in enlaces_ajenos(&String::from_utf8_lossy(&salida.stdout), &elegido.puertos) {
        desconectar(&origen, &destino);
    }
}

pub fn conectar(origen: &str, destino: &str) -> Result<(), String> {
    pw_link(&[origen, destino])
}

pub fn desconectar(origen: &str, destino: &str) {
    let _ = pw_link(&["-d", origen, destino]);
}

pub fn enlazar(dispositivo: &Dispositivo, captura: bool, unir: bool) -> Result<(), String> {
    for k in 0..2 {
        let Some(puerto) = dispositivo.puertos.get(k).or(dispositivo.puertos.last()) else {
            return Err("El aparato no tiene puertos".to_string());
        };
        let musa = format!("{CLIENTE}:{}_{}", if captura { "input" } else { "output" }, k + 1);
        let (origen, destino) = if captura { (puerto.as_str(), musa.as_str()) } else { (musa.as_str(), puerto.as_str()) };
        if unir {
            conectar(origen, destino)?;
        } else {
            desconectar(origen, destino);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALIDA_O: &str = "Midi-Bridge:Midi Through:(capture_0) Midi Through Port-0
alsa_output.pci-0000_03_00.6.analog-stereo:monitor_FL
alsa_output.pci-0000_03_00.6.analog-stereo:monitor_FR
alsa_input.pci-0000_03_00.6.analog-stereo:capture_FL
  |-> harmony_musa:input_1
alsa_input.pci-0000_03_00.6.analog-stereo:capture_FR
alsa_input.usb-Burr-Brown_from_TI_USB_Audio_CODEC-00.analog-stereo-input:capture_FL
alsa_input.usb-Burr-Brown_from_TI_USB_Audio_CODEC-00.analog-stereo-input:capture_FR
harmony_musa:output_1
";

    #[test]
    fn parsear_puertos_ignora_las_conexiones() {
        let puertos = parsear_puertos(SALIDA_O);
        assert!(puertos.contains(&"alsa_input.pci-0000_03_00.6.analog-stereo:capture_FL".to_string()));
        assert!(!puertos.iter().any(|p| p.contains("|->")));
        assert!(parsear_puertos("").is_empty());
    }

    #[test]
    fn agrupar_junta_los_dos_canales_de_cada_aparato() {
        let entradas = agrupar(&parsear_puertos(SALIDA_O), true);
        assert_eq!(entradas.len(), 2);
        assert_eq!(entradas[0].nombre, "Tarjeta de la laptop");
        assert_eq!(entradas[0].puertos.len(), 2);
        assert_eq!(entradas[1].nombre, "Burr-Brown from TI USB Audio CODEC");
        assert!(agrupar(&parsear_puertos(SALIDA_O), false).is_empty());
    }

    #[test]
    fn nombres_legibles() {
        assert_eq!(nombre_legible("alsa_output.pci-0000_03_00.1.hdmi-stereo"), "HDMI");
        assert_eq!(nombre_legible("alsa_output.pci-0000_03_00.6.analog-stereo"), "Tarjeta de la laptop");
        assert_eq!(nombre_legible("Zen"), "Zen");
    }

    #[test]
    fn los_ajustes_sobreviven_un_reinicio() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path());
        assert_eq!(AjustesSolo::leer(), None);
        let a = AjustesSolo { entrada_db: 10.0, salida_db: -6.0, preset: 3, preset_id: Some("x".into()), entrada: Some("alsa_input.x".into()), salida: None };
        a.guardar();
        assert_eq!(AjustesSolo::leer(), Some(a));
    }

    #[test]
    fn un_enlace_que_ya_existe_cuenta_como_exito() {
        assert_eq!(resultado_pw_link(false, "failed to link ports: File exists"), Ok(()));
        assert!(resultado_pw_link(false, "failed to link ports: No such file or directory").is_err());
        assert_eq!(resultado_pw_link(true, ""), Ok(()));
    }

    #[test]
    fn enlaces_ajenos_de_la_salida() {
        let texto = "harmony_musa:output_1
  |-> alsa_output.usb-X:playback_FL
  |-> alsa_output.pci-Y:playback_FL
harmony_musa:output_2
  |-> alsa_output.usb-X:playback_FR
alsa_input.usb-X:capture_FL
  |-> harmony_musa:input_1
";
        let elegidos = vec!["alsa_output.usb-X:playback_FL".to_string(), "alsa_output.usb-X:playback_FR".to_string()];
        assert_eq!(
            enlaces_ajenos(texto, &elegidos),
            vec![("harmony_musa:output_1".to_string(), "alsa_output.pci-Y:playback_FL".to_string())]
        );
    }

    #[test]
    fn conectar_a_un_puerto_que_no_existe_da_error_sin_panico() {
        assert!(conectar("no-existe:capture", "tampoco:in").is_err());
    }

    #[test]
    fn el_ultimo_preset_se_busca_por_id() {
        let lista: Vec<_> = ["a", "b", "c"].map(|id| musa_catalogo::preset_nuevo(id.into(), id.into(), "2026".into())).into();
        let ajustes = |preset, id: Option<&str>| AjustesSolo { preset, preset_id: id.map(String::from), ..Default::default() };
        assert_eq!(ajustes(2, Some("b")).indice(&lista), 1);
        assert_eq!(ajustes(2, Some("borrado")).indice(&lista), 2);
        assert_eq!(ajustes(2, None).indice(&lista), 2);
    }
}
