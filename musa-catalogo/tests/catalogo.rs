use std::collections::BTreeMap;
use std::fs;

use musa_catalogo::*;

fn config_vacia() -> BTreeMap<PedalId, PedalConfig> {
    BTreeMap::new()
}

fn preset_de_prueba(nombre: &str, creado: &str) -> Preset {
    let mut pedales = config_vacia();
    pedales.insert(
        PedalId::Reverb,
        PedalConfig {
            activo: true,
            valores: BTreeMap::from([("mezcla".to_string(), 0.4)]),
        },
    );
    Preset {
        version: VERSION_PRESET,
        id: format!("id-{nombre}"),
        nombre: nombre.to_string(),
        descripcion: "prueba".to_string(),
        peticion_original: "algo".to_string(),
        creado: creado.to_string(),
        pedales,
        gabinete: Default::default(),
    }
}

#[test]
fn catalogo_tiene_todos_los_pedales_en_orden() {
    let ids: Vec<PedalId> = catalogo().iter().map(|p| p.id).collect();
    assert_eq!(ids, ORDEN_CADENA.to_vec());
}

#[test]
fn rangos_coherentes() {
    for pedal in catalogo() {
        assert!(
            !pedal.params.is_empty(),
            "{} no tiene parámetros",
            pedal.nombre
        );
        for p in pedal.params {
            assert!(p.min < p.max, "{}.{}: min >= max", pedal.nombre, p.clave);
            assert!(
                p.min <= p.defecto && p.defecto <= p.max,
                "{}.{}: defecto fuera de rango",
                pedal.nombre,
                p.clave
            );
        }
    }
}

#[test]
fn spec_devuelve_el_pedal_pedido() {
    for id in ORDEN_CADENA {
        assert_eq!(spec(id).id, id);
    }
}

#[test]
fn validar_recorta_fuera_de_rango() {
    let mut pedales = config_vacia();
    pedales.insert(
        PedalId::Reverb,
        PedalConfig {
            activo: true,
            valores: BTreeMap::from([("mezcla".to_string(), 500.0)]),
        },
    );
    validar(&mut pedales);
    let max = spec(PedalId::Reverb)
        .params
        .iter()
        .find(|p| p.clave == "mezcla")
        .expect("la reverb debe tener 'mezcla'")
        .max;
    assert_eq!(pedales[&PedalId::Reverb].valores["mezcla"], max);
}

#[test]
fn validar_rellena_faltantes_y_quita_desconocidos() {
    let mut pedales = config_vacia();
    pedales.insert(
        PedalId::Chorus,
        PedalConfig {
            activo: true,
            valores: BTreeMap::from([("inventada".to_string(), 1.0)]),
        },
    );
    validar(&mut pedales);

    for id in ORDEN_CADENA {
        assert!(pedales.contains_key(&id), "falta {id:?}");
    }
    let delay = &pedales[&PedalId::Delay];
    assert!(!delay.activo);
    for p in spec(PedalId::Delay).params {
        assert_eq!(delay.valores[p.clave], p.defecto);
    }
    let chorus = &pedales[&PedalId::Chorus];
    assert!(chorus.activo);
    assert!(!chorus.valores.contains_key("inventada"));
    assert_eq!(chorus.valores.len(), spec(PedalId::Chorus).params.len());
}

#[test]
fn validar_redondea_discretos() {
    let pedal = catalogo()
        .iter()
        .find(|p| p.params.iter().any(|x| x.discreto))
        .expect("al menos un parámetro discreto (forma del trémolo, ping-pong)");
    let param = pedal.params.iter().find(|x| x.discreto).unwrap();
    let mut pedales = config_vacia();
    pedales.insert(
        pedal.id,
        PedalConfig {
            activo: true,
            valores: BTreeMap::from([(param.clave.to_string(), param.min + 0.6)]),
        },
    );
    validar(&mut pedales);
    assert_eq!(pedales[&pedal.id].valores[param.clave], param.min + 1.0);
}

#[test]
fn describir_menciona_cada_pedal_y_rango() {
    let texto = describir_para_llm();
    for pedal in catalogo() {
        assert!(
            texto.contains(pedal.nombre),
            "falta el pedal {}",
            pedal.nombre
        );
        for p in pedal.params {
            assert!(texto.contains(p.clave), "falta el parámetro {}", p.clave);
        }
    }
}

#[test]
fn esquema_exige_campos() {
    let esquema = esquema_json();
    let requeridos: Vec<&str> = esquema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for campo in ["nombre", "descripcion", "prompt_icono", "pedales"] {
        assert!(requeridos.contains(&campo), "falta {campo} en required");
    }
    let pedales = esquema["properties"]["pedales"]["properties"]
        .as_object()
        .unwrap();
    for clave in [
        "compresor",
        "eq",
        "chorus",
        "phaser",
        "tremolo",
        "delay",
        "reverb",
    ] {
        assert!(pedales.contains_key(clave), "falta {clave} en el esquema");
    }
}

#[test]
fn slug_seguro() {
    assert_eq!(slug("Nébula Ñandú / 2!"), "nebula-nandu-2");
    assert_eq!(slug(""), "preset");
    assert_eq!(slug("  ¡¡¡  "), "preset");
    let largo = slug(&"Nébula ".repeat(60));
    assert!(largo.len() <= 48 && !largo.ends_with('-'), "{largo}");
}

#[test]
fn listar_ignora_corruptos() {
    let dir = tempfile::tempdir().unwrap();
    let b = preset_de_prueba("b", "2026-11-02T10:00:00Z");
    let a = preset_de_prueba("a", "2026-11-01T10:00:00Z");
    escribir_preset_atomico(&dir.path().join("b"), &b).unwrap();
    escribir_preset_atomico(&dir.path().join("a"), &a).unwrap();
    fs::create_dir(dir.path().join("roto")).unwrap();
    fs::write(
        dir.path().join("roto/preset.json"),
        "{\"version\": 1, \"id\": \"x",
    )
    .unwrap();

    let lista = listar_presets(dir.path());
    let nombres: Vec<&str> = lista.iter().map(|(_, p)| p.nombre.as_str()).collect();
    assert_eq!(nombres, ["a", "b"]);
    assert_eq!(lista[0].0, dir.path().join("a"));
}

#[test]
fn listar_dir_inexistente_es_vacio() {
    let dir = tempfile::tempdir().unwrap();
    assert!(listar_presets(&dir.path().join("no-existe")).is_empty());
}

#[test]
fn escritura_atomica_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let destino = dir.path().join("nebula");
    let mut p = preset_de_prueba("Nébula", "2026-11-01T10:00:00Z");
    preparar_preset(&mut p);
    escribir_preset_atomico(&destino, &p).unwrap();

    assert_eq!(leer_preset(&destino.join("preset.json")).unwrap(), p);
    let sobrantes: Vec<_> = fs::read_dir(&destino)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(sobrantes.is_empty(), "quedó un archivo temporal");
}

#[test]
fn leer_preset_corrupto_da_error() {
    let dir = tempfile::tempdir().unwrap();
    let ruta = dir.path().join("preset.json");
    fs::write(&ruta, "no es json").unwrap();
    assert!(leer_preset(&ruta).is_err());
}

#[test]
fn preset_json_usa_claves_snake_case() {
    let p = preset_de_prueba("x", "2026-11-01T10:00:00Z");
    let json = serde_json::to_value(&p).unwrap();
    assert!(json["pedales"].get("reverb").is_some());
}

#[test]
fn pedal_apagado_sin_valores_se_lee() {
    let config: PedalConfig = serde_json::from_str(r#"{"activo": false}"#).unwrap();
    assert!(!config.activo);
    assert!(config.valores.is_empty());
}

#[test]
fn esquema_pide_decidir_cada_pedal() {
    let esquema = esquema_json();
    let requeridos = esquema["properties"]["pedales"]["required"]
        .as_array()
        .unwrap();
    assert_eq!(requeridos.len(), PEDALES);
}

#[test]
fn el_nombre_libre_agrega_numero_si_ya_existe() {
    let uno = preset_nuevo("Mi sonido".into(), "a".into(), "2026-12-13".into());
    assert_eq!(nombre_libre("Mi sonido", &[]), "Mi sonido");
    assert_eq!(nombre_libre("Mi sonido", std::slice::from_ref(&uno)), "Mi sonido 2");
    let dos = preset_nuevo("Mi sonido 2".into(), "b".into(), "2026-12-13".into());
    assert_eq!(nombre_libre("Mi sonido", &[uno, dos]), "Mi sonido 3");
    let mayusculas = preset_nuevo("MI SONIDO".into(), "c".into(), "2026-12-13".into());
    assert_eq!(nombre_libre("Mi sonido", &[mayusculas]), "Mi sonido 2");
}

#[test]
fn un_preset_nuevo_solo_trae_la_puerta_encendida() {
    let p = preset_nuevo("Mi sonido".into(), "id".into(), "2026-12-13T10:00:00".into());
    assert!(es_hecho_a_mano(&p));
    assert_eq!(p.descripcion, "Hecho a mano");
    assert_eq!(p.version, VERSION_PRESET);
    for spec in catalogo() {
        let pedal = &p.pedales[&spec.id];
        assert_eq!(pedal.activo, spec.id == PedalId::Puerta);
        for param in spec.params {
            assert_eq!(pedal.valores[param.clave], param.defecto);
        }
    }
    let texto = serde_json::to_string(&p).unwrap();
    let mut leido: Preset = serde_json::from_str(&texto).unwrap();
    preparar_preset(&mut leido);
    assert_eq!(leido, p);
}

#[test]
fn el_doblador_solo_se_escribe_si_se_usa() {
    let mut p = preset_nuevo("Mi sonido".into(), "id".into(), "2027-01-01".into());
    let escrito = |p: &Preset| serde_json::to_string(p).unwrap().contains("doblador");
    assert!(!escrito(&p));
    p.pedales.get_mut(&PedalId::Doblador).unwrap().valores.insert("apertura".into(), 0.5);
    assert!(escrito(&p));
    validar(&mut p.pedales);
    let mut leido: Preset = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    preparar_preset(&mut leido);
    assert_eq!(leido, p);
}

#[test]
fn intervalos_con_nombre_musical() {
    let p = spec(PedalId::Octavador).params.iter().find(|p| p.clave == "intervalo_1").unwrap();
    assert_eq!(formatear_valor(p, -12.0), "-12 octava");
    assert_eq!(formatear_valor(p, 7.0), "+7 quinta");
    assert_eq!(formatear_valor(p, -5.0), "-5 cuarta");
    assert_eq!(formatear_valor(p, 0.0), "0 unísono");
    assert_eq!(formatear_valor(p, 2.0), "+2");
    assert_eq!(formatear_valor(p, 24.0), "+24 2 octavas");
    assert_eq!(formatear_valor(p, 6.6), "+7 quinta");
}

fn preset_con_modo(version: u32, modo: f32) -> Preset {
    let mut preset = preset_de_prueba("metal", "2026-01-01");
    preset.version = version;
    preset.pedales.insert(
        PedalId::Overdrive,
        PedalConfig { activo: true, valores: BTreeMap::from([("modo".to_string(), modo)]) },
    );
    preset
}

#[test]
fn migrar_metal_viejo() {
    let mut preset = preset_con_modo(1, 2.0);
    preparar_preset(&mut preset);
    assert_eq!(preset.pedales[&PedalId::Overdrive].valores["modo"], 5.0);
    assert_eq!(preset.version, VERSION_PRESET);
    assert_eq!(VERSION_PRESET, 2);
}

#[test]
fn migrar_no_toca_presets_nuevos() {
    let mut preset = preset_con_modo(2, 2.0);
    preparar_preset(&mut preset);
    assert_eq!(preset.pedales[&PedalId::Overdrive].valores["modo"], 2.0);
    let mut viejo = preset_con_modo(1, 1.0);
    preparar_preset(&mut viejo);
    preparar_preset(&mut viejo);
    assert_eq!(viejo.pedales[&PedalId::Overdrive].valores["modo"], 1.0);
}

#[test]
fn opciones_por_pedal() {
    assert_eq!(opciones(PedalId::Octavador, "tipo"), &["Mono", "Poli"]);
    assert_eq!(opciones(PedalId::Delay, "tipo"), &["Digital", "Cinta", "Reversa", "Modulado"]);
    assert_eq!(opciones(PedalId::Reverb, "tipo"), &["Sala", "Placa", "Resorte", "Shimmer", "Modulada"]);
    assert_eq!(
        opciones(PedalId::Overdrive, "modo"),
        &["Boost", "Overdrive", "Crunch", "Distorsión", "Fuzz", "Metal"]
    );
}

#[test]
fn brillo_solo_en_shimmer() {
    let brillo = spec(PedalId::Reverb).params.iter().find(|p| p.clave == "brillo").unwrap();
    let mezcla = spec(PedalId::Reverb).params.iter().find(|p| p.clave == "mezcla").unwrap();
    assert!(aplica(brillo, 3.0));
    assert!(!aplica(brillo, 0.0));
    assert!(aplica(mezcla, 0.0));
    let valores = BTreeMap::from([("tipo".to_string(), 3.0)]);
    assert_eq!(tipo_actual(PedalId::Reverb, &valores), 3.0);
    assert_eq!(tipo_actual(PedalId::Overdrive, &BTreeMap::from([("modo".to_string(), 4.0)])), 4.0);
    assert_eq!(tipo_actual(PedalId::Chorus, &BTreeMap::new()), 0.0);
}

#[test]
fn el_gabinete_viaja_con_el_preset() {
    let viejo: Preset = serde_json::from_str(&serde_json::to_string(&preset_de_prueba("x", "2026")).unwrap().replace(",\"gabinete\":\"guitarra\"", "")).unwrap();
    assert_eq!(viejo.gabinete, Gabinete::Guitarra);
    let mut bajo = preset_de_prueba("y", "2026");
    bajo.gabinete = Gabinete::Bajo;
    assert!(serde_json::to_string(&bajo).unwrap().contains("\"gabinete\":\"bajo\""));
    for g in Gabinete::GUITARRA.into_iter().chain(Gabinete::BAJO).chain([Gabinete::Apagado]) {
        let texto = serde_json::to_string(&g).unwrap();
        assert_eq!(serde_json::from_str::<Gabinete>(&texto).unwrap(), g);
        assert_eq!(g.es_bajo(), texto.starts_with("\"bajo"));
    }
}

#[test]
fn carpetas_copiadas_no_comparten_id() {
    let dir = tempfile::tempdir().unwrap();
    let preset = musa_catalogo::preset_nuevo("Nube".into(), "abc".into(), "2026".into());
    for carpeta in ["nube", "nube-copia"] {
        musa_catalogo::escribir_preset_atomico(&dir.path().join(carpeta), &preset).unwrap();
    }
    let lista = musa_catalogo::listar_presets(dir.path());
    assert_ne!(lista[0].1.id, lista[1].1.id);
    for (carpeta, preset) in &lista {
        assert!(!musa_catalogo::es_ajena(carpeta, preset));
    }
    assert!(musa_catalogo::es_ajena(&lista[0].0, &lista[1].1));
}

#[test]
fn un_preset_de_otra_version_no_se_pisa() {
    let dir = tempfile::tempdir().unwrap();
    let mut preset = musa_catalogo::preset_nuevo("Futuro".into(), "f".into(), "2030".into());
    preset.version = musa_catalogo::VERSION_PRESET + 1;
    musa_catalogo::escribir_preset_atomico(dir.path(), &preset).unwrap();
    assert!(musa_catalogo::leer_preset(&dir.path().join("preset.json")).is_err());
    assert!(musa_catalogo::es_ajena(dir.path(), &preset));
}

#[test]
fn nombres_que_windows_no_acepta() {
    assert_eq!(slug("CON"), "preset-con");
    assert_eq!(slug("com1"), "preset-com1");
    assert_eq!(slug("Compas"), "compas");
    assert_eq!(musa_catalogo::nombre_corto(&"ñ".repeat(500)).chars().count(), 60);
}
