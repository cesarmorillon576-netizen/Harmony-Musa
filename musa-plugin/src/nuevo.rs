use std::path::{Path, PathBuf};

use musa_catalogo::{es_hecho_a_mano, nombre_libre, preset_nuevo, slug, Preset};

use crate::iconos;
use crate::idioma::tr;
use crate::presets::MAXIMO_PRESETS;

pub(crate) const DE_FABRICA: [&str; 7] = [
    include_str!("../fabrica/blues.json"),
    include_str!("../fabrica/funk.json"),
    include_str!("../fabrica/ambiente.json"),
    include_str!("../fabrica/metal.json"),
    include_str!("../fabrica/sombrero.json"),
    include_str!("../fabrica/cosmico.json"),
    include_str!("../fabrica/bajo.json"),
];

pub fn estrenar(dir: &Path) {
    if dir.exists() {
        return;
    }
    for mut preset in DE_FABRICA.iter().filter_map(|texto| serde_json::from_str::<Preset>(texto).ok()) {
        preset.nombre = tr(&preset.nombre).into();
        preset.descripcion = tr(&preset.descripcion).into();
        let _ = agregar(dir, preset, &[]);
    }
}

pub fn crear(dir: &Path, existentes: &[Preset]) -> Result<(PathBuf, Preset), String> {
    let creado = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    agregar(dir, preset_nuevo(tr("Mi sonido").into(), uuid::Uuid::new_v4().to_string(), creado), existentes)
}

pub fn agregar(dir: &Path, mut preset: Preset, existentes: &[Preset]) -> Result<(PathBuf, Preset), String> {
    if existentes.len() >= MAXIMO_PRESETS {
        return Err(tr("Llegaste al límite de {n} presets").replace("{n}", &MAXIMO_PRESETS.to_string()));
    }
    preset.nombre = nombre_libre(&preset.nombre, existentes);
    let base = slug(&preset.nombre);
    let mut carpeta = dir.join(&base);
    if carpeta.exists() {
        let sufijo: String = preset.id.chars().take(8).collect();
        carpeta = dir.join(format!("{base}-{sufijo}"));
    }
    musa_catalogo::escribir_preset_atomico(&carpeta, &preset).map_err(|e| format!("No se pudo crear el preset: {e}"))?;
    iconos::guardar(&carpeta, &preset.nombre)?;
    Ok((carpeta, preset))
}

pub fn renombrar(carpeta: &Path, preset: &mut Preset, nombre: &str) -> Result<(), String> {
    let nombre = musa_catalogo::nombre_corto(nombre);
    if nombre.is_empty() || nombre == preset.nombre {
        return Ok(());
    }
    preset.nombre = nombre;
    musa_catalogo::escribir_preset_atomico(carpeta, preset).map_err(|e| format!("No se pudo renombrar: {e}"))?;
    if es_hecho_a_mano(preset) {
        let _ = iconos::guardar(carpeta, &preset.nombre);
    }
    Ok(())
}

pub fn completar_iconos(dir: &Path) {
    for (carpeta, preset) in musa_catalogo::listar_presets(dir) {
        if !carpeta.join("icono.png").exists() {
            let _ = iconos::guardar(&carpeta, &preset.nombre);
        }
    }
}

#[cfg(test)]
mod tests {
    use musa_catalogo::preset_nuevo;

    use super::*;
    use crate::presets::MAXIMO_PRESETS;

    #[test]
    fn la_primera_vez_trae_presets_y_no_regresan_si_los_borran() {
        let raiz = tempfile::tempdir().unwrap();
        let dir = raiz.path().join("presets");
        estrenar(&dir);
        let lista = musa_catalogo::listar_presets(&dir);
        let nombres: Vec<_> = lista.iter().map(|(_, p)| p.nombre.as_str()).collect();
        assert_eq!(nombres, ["Blues de medianoche", "Funk de banqueta", "Marea", "Toro de bronce", "Sombrero de Copa", "Funk Cósmico", "Bajo Eléctrico"]);
        for ((carpeta, preset), texto) in lista.iter().zip(DE_FABRICA) {
            assert!(carpeta.join("icono.png").exists());
            let mut original: Preset = serde_json::from_str(texto).unwrap();
            musa_catalogo::preparar_preset(&mut original);
            assert_eq!(*preset, original);
            std::fs::remove_dir_all(carpeta).unwrap();
        }
        estrenar(&dir);
        assert!(musa_catalogo::listar_presets(&dir).is_empty());
    }

    #[test]
    fn crear_escribe_preset_e_icono_con_nombre_libre() {
        let dir = tempfile::tempdir().unwrap();
        let (carpeta, p) = crear(dir.path(), &[]).unwrap();
        assert_eq!(p.nombre, "Mi sonido");
        assert_eq!(musa_catalogo::leer_preset(&carpeta.join("preset.json")).unwrap(), p);
        assert!(carpeta.join("icono.png").exists());
        let (otra, segundo) = crear(dir.path(), &[p]).unwrap();
        assert_eq!(segundo.nombre, "Mi sonido 2");
        assert_ne!(otra, carpeta);
    }

    #[test]
    fn crear_se_niega_al_llegar_al_limite() {
        let dir = tempfile::tempdir().unwrap();
        let llenos: Vec<Preset> = (0..MAXIMO_PRESETS).map(|k| preset_nuevo(format!("p{k}"), format!("{k}"), "x".into())).collect();
        let error = crear(dir.path(), &llenos).unwrap_err();
        assert_eq!(error, "Llegaste al límite de 128 presets");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn renombrar_un_preset_de_qwen_conserva_su_icono() {
        let dir = tempfile::tempdir().unwrap();
        let carpeta = dir.path().join("fuego");
        let mut p = preset_nuevo("Fuego".into(), "q".into(), "x".into());
        p.peticion_original = "algo con fuego".into();
        musa_catalogo::escribir_preset_atomico(&carpeta, &p).unwrap();
        std::fs::write(carpeta.join("icono.png"), b"fastsd").unwrap();
        renombrar(&carpeta, &mut p, "Fuego Negro").unwrap();
        assert_eq!(p.nombre, "Fuego Negro");
        assert_eq!(musa_catalogo::leer_preset(&carpeta.join("preset.json")).unwrap().nombre, "Fuego Negro");
        assert_eq!(std::fs::read(carpeta.join("icono.png")).unwrap(), b"fastsd");
    }

    #[test]
    fn renombrar_a_mano_redibuja_el_icono() {
        let dir = tempfile::tempdir().unwrap();
        let (carpeta, mut p) = crear(dir.path(), &[]).unwrap();
        let antes = std::fs::read(carpeta.join("icono.png")).unwrap();
        renombrar(&carpeta, &mut p, "Fuego Negro").unwrap();
        assert_ne!(std::fs::read(carpeta.join("icono.png")).unwrap(), antes);
    }

    #[test]
    fn renombrar_a_vacio_no_cambia_el_nombre() {
        let dir = tempfile::tempdir().unwrap();
        let (carpeta, mut p) = crear(dir.path(), &[]).unwrap();
        renombrar(&carpeta, &mut p, "   ").unwrap();
        assert_eq!(p.nombre, "Mi sonido");
    }

    #[test]
    fn completar_iconos_solo_dibuja_los_que_faltan() {
        let dir = tempfile::tempdir().unwrap();
        let (carpeta, _) = crear(dir.path(), &[]).unwrap();
        std::fs::remove_file(carpeta.join("icono.png")).unwrap();
        let qwen = dir.path().join("qwen");
        let mut p = preset_nuevo("Qwen".into(), "q".into(), "x".into());
        p.peticion_original = "algo".into();
        musa_catalogo::escribir_preset_atomico(&qwen, &p).unwrap();
        std::fs::write(qwen.join("icono.png"), b"fastsd").unwrap();
        completar_iconos(dir.path());
        assert!(carpeta.join("icono.png").exists());
        assert_eq!(std::fs::read(qwen.join("icono.png")).unwrap(), b"fastsd");
    }
}
