use std::path::{Path, PathBuf};

use ia_flujo::Config;
use serde::{Deserialize, Serialize};

const EJEMPLO: &str = include_str!("../../config.ejemplo.toml");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub presets_dir: Option<PathBuf>,
    pub ia: Config,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn expandir(ruta: &Path) -> PathBuf {
    match ruta.strip_prefix("~") {
        Ok(resto) => home().join(resto),
        Err(_) => ruta.to_path_buf(),
    }
}

fn fusionar(base: &mut toml::Table, extra: toml::Table) {
    for (clave, valor) in extra {
        match (base.get_mut(&clave), valor) {
            (Some(toml::Value::Table(b)), toml::Value::Table(e)) => fusionar(b, e),
            (_, v) => {
                base.insert(clave, v);
            }
        }
    }
}

impl AppConfig {
    pub fn por_defecto() -> Self {
        Self::desde_toml(EJEMPLO).expect("config.ejemplo.toml es válido")
    }

    pub fn desde_toml(texto: &str) -> Result<Self, String> {
        let mut base: toml::Table = toml::from_str(EJEMPLO).expect("config.ejemplo.toml es válido");
        let propia: toml::Table = toml::from_str(texto).map_err(|e| e.to_string())?;
        fusionar(&mut base, propia);
        let mut cfg: Self = base
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        cfg.presets_dir = cfg.presets_dir.as_deref().map(expandir);
        cfg.ia.fastsd_dir = expandir(&cfg.ia.fastsd_dir);
        cfg.ia.tts.referencia_wav = cfg.ia.tts.referencia_wav.as_deref().map(expandir);
        Ok(cfg)
    }

    pub fn ruta() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(".config"))
            .join("harmony-musa/config.toml")
    }

    pub fn cargar() -> (Self, Option<String>) {
        match std::fs::read_to_string(Self::ruta()) {
            Ok(texto) => match Self::desde_toml(&texto) {
                Ok(cfg) => (cfg, None),
                Err(e) => (
                    Self::por_defecto(),
                    Some(format!(
                        "{}: {e}; se usa la configuración por defecto",
                        Self::ruta().display()
                    )),
                ),
            },
            Err(_) => (Self::por_defecto(), None),
        }
    }

    pub fn dir_presets(&self) -> PathBuf {
        self.presets_dir
            .clone()
            .unwrap_or_else(|| home().join(".local/share/musa/presets"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_ejemplo_se_lee() {
        let texto = include_str!("../../config.ejemplo.toml");
        let cfg = AppConfig::desde_toml(texto).unwrap();
        assert_eq!(cfg.ia.modelo, "qwen3.5:4b-q4_K_M");
        assert_eq!(cfg.ia.fastsd_puerto, 8000);
    }

    #[test]
    fn por_defecto_apunta_a_las_rutas_del_equipo() {
        let cfg = AppConfig::por_defecto();
        assert!(cfg.ia.fastsd_dir.ends_with("Proyectos/fastsdcpu"));
        assert!(cfg.dir_presets().ends_with("musa/presets"));
        assert_eq!(cfg.ia.ollama_comando.as_deref(), Some("ollama serve"));
    }

    #[test]
    fn config_parcial_completa_con_el_ejemplo() {
        let cfg = AppConfig::desde_toml("[ia]\nmodelo = \"otro\"").unwrap();
        assert_eq!(cfg.ia.modelo, "otro");
        assert_eq!(cfg.ia.fastsd_puerto, 8000);
        assert!(cfg.ia.fastsd_dir.ends_with("Proyectos/fastsdcpu"));
    }

    #[test]
    fn toml_invalido_da_error_legible() {
        let error = AppConfig::desde_toml("presets_dir = ").unwrap_err();
        assert!(!error.is_empty());
    }

    #[test]
    #[ignore]
    fn voz_real_habla() {
        use ia_flujo::Voz;
        let cfg = AppConfig::por_defecto();
        let inicio = std::time::Instant::now();
        let muestras = ia_flujo::VozProceso { cfg: cfg.ia.tts }
            .decir("Tu preset Nébula está listo")
            .unwrap();
        let segundos = muestras.len() as f32 / ia_flujo::FRECUENCIA_VOZ as f32;
        println!(
            "{segundos:.1} s de audio en {:.1} s",
            inicio.elapsed().as_secs_f32()
        );
        assert!(segundos > 1.0);
    }
}
