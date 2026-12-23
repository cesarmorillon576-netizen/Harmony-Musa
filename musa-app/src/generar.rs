use std::path::{Path, PathBuf};

use ia_flujo::{Config, ErrorFlujo, Voz};
use image::RgbImage;
use musa_catalogo::Preset;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Paso {
    Pensando,
    DibujandoIcono,
    Guardando,
    Hablando,
    Listo,
    Error(String),
}

pub trait Servicios {
    fn llm(&mut self, sistema: &str, usuario: &str, esquema: &Value) -> Result<Value, ErrorFlujo>;
    fn imagen(&mut self, prompt: &str) -> Result<RgbImage, ErrorFlujo>;
}

pub struct ServiciosReales<'a> {
    pub cfg: &'a Config,
}

impl Servicios for ServiciosReales<'_> {
    fn llm(&mut self, sistema: &str, usuario: &str, esquema: &Value) -> Result<Value, ErrorFlujo> {
        ia_flujo::llm_json(self.cfg, sistema, usuario, esquema)
    }

    fn imagen(&mut self, prompt: &str) -> Result<RgbImage, ErrorFlujo> {
        ia_flujo::generar_imagen(self.cfg, prompt)
    }
}

pub struct Resultado {
    pub carpeta: PathBuf,
    pub preset: Preset,
    pub aviso: Option<Vec<f32>>,
    pub detalle: Option<String>,
}

pub const LADO_ICONO: u32 = 256;
pub const ANTISISEO_FIJO: f32 = 0.5;

pub fn icono_por_defecto() -> RgbImage {
    let centro = LADO_ICONO as f32 / 2.0;
    RgbImage::from_fn(LADO_ICONO, LADO_ICONO, |x, y| {
        let d = ((x as f32 - centro).powi(2) + (y as f32 - centro).powi(2)).sqrt() / centro;
        if d < 0.62 {
            let luz = 1.0 - d / 0.62 * 0.45;
            image::Rgb([(106.0 * luz) as u8, (98.0 * luz) as u8, (84.0 * luz) as u8])
        } else if d < 0.66 {
            image::Rgb([201, 162, 107])
        } else {
            image::Rgb([30, 30, 28])
        }
    })
}

pub fn crear_carpeta_libre(dir: &Path, nombre: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let base = musa_catalogo::slug(nombre);
    for n in 1.. {
        let candidata = if n == 1 {
            dir.join(&base)
        } else {
            dir.join(format!("{base}-{n}"))
        };
        match std::fs::create_dir(&candidata) {
            Ok(()) => return Ok(candidata),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

fn fallar(avisar: &dyn Fn(Paso), mensaje: String) -> String {
    avisar(Paso::Error(mensaje.clone()));
    mensaje
}

fn guardar_icono(carpeta: &Path, icono: &RgbImage) -> Result<(), String> {
    let temporal = carpeta.join("icono.png.tmp.png");
    icono.save(&temporal).map_err(|e| e.to_string())?;
    std::fs::rename(&temporal, carpeta.join("icono.png")).map_err(|e| e.to_string())
}

pub fn generar_preset(
    servicios: &mut dyn Servicios,
    voz: &mut dyn Voz,
    dir: &Path,
    peticion: &str,
    avisar: &dyn Fn(Paso),
) -> Result<Resultado, String> {
    avisar(Paso::Pensando);
    let respuesta = servicios
        .llm(
            &crate::prompt::prompt_sistema(),
            peticion,
            &musa_catalogo::esquema_json(),
        )
        .map_err(|e| fallar(avisar, e.to_string()))?;
    let mut ia: musa_catalogo::PresetIa = serde_json::from_value(respuesta).map_err(|e| {
        fallar(
            avisar,
            format!("La respuesta del modelo no es un preset: {e}"),
        )
    })?;
    musa_catalogo::validar(&mut ia.pedales);
    if let Some(puerta) = ia.pedales.get_mut(&musa_catalogo::PedalId::Puerta) {
        puerta
            .valores
            .insert("antisiseo".to_string(), ANTISISEO_FIJO);
    }

    avisar(Paso::DibujandoIcono);
    let mut detalle = None;
    let icono = match servicios.imagen(&ia.prompt_icono) {
        Ok(imagen) => image::imageops::resize(
            &imagen,
            LADO_ICONO,
            LADO_ICONO,
            image::imageops::FilterType::Lanczos3,
        ),
        Err(e) => {
            detalle = Some(format!("Icono por defecto: {e}"));
            icono_por_defecto()
        }
    };

    avisar(Paso::Guardando);
    let preset = Preset {
        version: musa_catalogo::VERSION_PRESET,
        id: uuid::Uuid::new_v4().to_string(),
        nombre: nombre_seguro(&ia.nombre),
        descripcion: ia.descripcion.trim().to_string(),
        peticion_original: peticion.to_string(),
        creado: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        pedales: ia.pedales,
        gabinete: Default::default(),
    };
    let carpeta =
        crear_carpeta_libre(dir, &preset.nombre).map_err(|e| fallar(avisar, e.to_string()))?;
    let escrito = guardar_icono(&carpeta, &icono).and_then(|_| {
        musa_catalogo::escribir_preset_atomico(&carpeta, &preset).map_err(|e| e.to_string())
    });
    if let Err(e) = escrito {
        let _ = std::fs::remove_dir_all(&carpeta);
        return Err(fallar(avisar, e));
    }

    avisar(Paso::Hablando);
    let aviso = voz
        .decir(&format!("Tu preset {} está listo", preset.nombre))
        .ok();

    avisar(Paso::Listo);
    Ok(Resultado {
        carpeta,
        preset,
        aviso,
        detalle,
    })
}

fn nombre_seguro(nombre: &str) -> String {
    let limpio: String = nombre.trim().chars().take(60).collect();
    if limpio.trim().is_empty() {
        "Sin nombre".to_string()
    } else {
        limpio.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use musa_catalogo::{listar_presets, PedalId};
    use serde_json::json;

    use super::*;

    struct Falsos {
        llm_falla: bool,
        imagen_falla: bool,
        nombre: &'static str,
    }

    impl Servicios for Falsos {
        fn llm(&mut self, _s: &str, _u: &str, _e: &Value) -> Result<Value, ErrorFlujo> {
            if self.llm_falla {
                return Err(ErrorFlujo::OllamaNoResponde);
            }
            Ok(json!({
                "nombre": self.nombre,
                "descripcion": "Un sonido de prueba",
                "prompt_icono": "amphora, gold, stars",
                "pedales": { "reverb": { "activo": true, "valores": { "mezcla": 0.5 } } }
            }))
        }

        fn imagen(&mut self, _prompt: &str) -> Result<RgbImage, ErrorFlujo> {
            if self.imagen_falla {
                return Err(ErrorFlujo::FastsdMurio);
            }
            Ok(RgbImage::from_pixel(512, 512, image::Rgb([10, 200, 30])))
        }
    }

    struct VozFalsa {
        falla: bool,
        dicho: RefCell<Vec<String>>,
    }

    impl Voz for VozFalsa {
        fn decir(&mut self, texto: &str) -> Result<Vec<f32>, ErrorFlujo> {
            if self.falla {
                return Err(ErrorFlujo::Otro("sin voz".into()));
            }
            self.dicho.borrow_mut().push(texto.to_string());
            Ok(vec![0.1; 2400])
        }
    }

    fn falsos() -> Falsos {
        Falsos {
            llm_falla: false,
            imagen_falla: false,
            nombre: "Nébula",
        }
    }

    fn voz(falla: bool) -> VozFalsa {
        VozFalsa {
            falla,
            dicho: RefCell::new(Vec::new()),
        }
    }

    #[test]
    fn flujo_feliz_guarda_preset_e_icono() {
        let dir = tempfile::tempdir().unwrap();
        let pasos = RefCell::new(Vec::new());
        let mut v = voz(false);
        let r = generar_preset(&mut falsos(), &mut v, dir.path(), "algo espacial", &|p| {
            pasos.borrow_mut().push(p)
        })
        .unwrap();
        assert_eq!(r.carpeta, dir.path().join("nebula"));
        assert!(r.carpeta.join("icono.png").exists());
        let guardados = listar_presets(dir.path());
        assert_eq!(guardados.len(), 1);
        let preset = &guardados[0].1;
        assert_eq!(preset.nombre, "Nébula");
        assert_eq!(preset.peticion_original, "algo espacial");
        assert_eq!(preset.pedales.len(), musa_catalogo::PEDALES);
        assert!(preset.pedales[&PedalId::Reverb].activo);
        assert!(!preset.pedales[&PedalId::Delay].activo);
        let icono = image::open(r.carpeta.join("icono.png")).unwrap();
        assert_eq!((icono.width(), icono.height()), (LADO_ICONO, LADO_ICONO));
        assert_eq!(v.dicho.borrow().as_slice(), ["Tu preset Nébula está listo"]);
        assert!(r.aviso.is_some());
        assert_eq!(
            pasos.into_inner(),
            vec![
                Paso::Pensando,
                Paso::DibujandoIcono,
                Paso::Guardando,
                Paso::Hablando,
                Paso::Listo
            ]
        );
    }

    #[test]
    fn falla_icono_igual_guarda() {
        let dir = tempfile::tempdir().unwrap();
        let mut servicios = falsos();
        servicios.imagen_falla = true;
        let r = generar_preset(&mut servicios, &mut voz(false), dir.path(), "x", &|_| {}).unwrap();
        let icono = image::open(r.carpeta.join("icono.png")).unwrap().to_rgb8();
        assert_eq!(icono, icono_por_defecto());
        assert_eq!(listar_presets(dir.path()).len(), 1);
    }

    #[test]
    fn falla_voz_igual_guarda() {
        let dir = tempfile::tempdir().unwrap();
        let r = generar_preset(&mut falsos(), &mut voz(true), dir.path(), "x", &|_| {}).unwrap();
        assert!(r.aviso.is_none());
        assert_eq!(listar_presets(dir.path()).len(), 1);
    }

    #[test]
    fn falla_llm_no_guarda() {
        let dir = tempfile::tempdir().unwrap();
        let mut servicios = falsos();
        servicios.llm_falla = true;
        let pasos = RefCell::new(Vec::new());
        let r = generar_preset(&mut servicios, &mut voz(false), dir.path(), "x", &|p| {
            pasos.borrow_mut().push(p)
        });
        assert!(r.is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(matches!(pasos.into_inner().last(), Some(Paso::Error(_))));
    }

    #[test]
    fn llm_con_json_raro_no_guarda() {
        struct Raro;
        impl Servicios for Raro {
            fn llm(&mut self, _s: &str, _u: &str, _e: &Value) -> Result<Value, ErrorFlujo> {
                Ok(json!({"hola": 1}))
            }
            fn imagen(&mut self, _p: &str) -> Result<RgbImage, ErrorFlujo> {
                unreachable!()
            }
        }
        let dir = tempfile::tempdir().unwrap();
        assert!(generar_preset(&mut Raro, &mut voz(false), dir.path(), "x", &|_| {}).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn nombre_repetido_usa_sufijo() {
        let dir = tempfile::tempdir().unwrap();
        let a = generar_preset(&mut falsos(), &mut voz(false), dir.path(), "x", &|_| {}).unwrap();
        let b = generar_preset(&mut falsos(), &mut voz(false), dir.path(), "x", &|_| {}).unwrap();
        assert_eq!(a.carpeta.file_name().unwrap(), "nebula");
        assert_eq!(b.carpeta.file_name().unwrap(), "nebula-2");
        assert_ne!(a.preset.id, b.preset.id);
    }

    #[test]
    fn nombre_vacio_o_larguisimo_no_rompe() {
        let dir = tempfile::tempdir().unwrap();
        let mut vacio = falsos();
        vacio.nombre = "   ";
        let r = generar_preset(&mut vacio, &mut voz(false), dir.path(), "x", &|_| {}).unwrap();
        assert_eq!(r.preset.nombre, "Sin nombre");
        let mut largo = falsos();
        largo.nombre = "Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula Nébula";
        let r = generar_preset(&mut largo, &mut voz(false), dir.path(), "x", &|_| {}).unwrap();
        assert!(r.preset.nombre.chars().count() <= 60);
        assert!(r.carpeta.exists());
    }

    #[test]
    fn icono_por_defecto_tiene_su_tamano() {
        assert_eq!(icono_por_defecto().dimensions(), (LADO_ICONO, LADO_ICONO));
    }

    #[test]
    fn la_ia_no_controla_el_antisiseo() {
        struct ConAntisiseo;
        impl Servicios for ConAntisiseo {
            fn llm(&mut self, _s: &str, _u: &str, _e: &Value) -> Result<Value, ErrorFlujo> {
                Ok(json!({
                    "nombre": "Prueba", "descripcion": "x", "prompt_icono": "amphora",
                    "pedales": { "puerta": { "activo": true, "valores": { "umbral_db": -50, "release_ms": 150, "antisiseo": 1.0 } } }
                }))
            }
            fn imagen(&mut self, _p: &str) -> Result<RgbImage, ErrorFlujo> {
                Err(ErrorFlujo::FastsdMurio)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let r =
            generar_preset(&mut ConAntisiseo, &mut voz(false), dir.path(), "x", &|_| {}).unwrap();
        assert_eq!(
            r.preset.pedales[&PedalId::Puerta].valores["antisiseo"],
            ANTISISEO_FIJO
        );
    }
}
