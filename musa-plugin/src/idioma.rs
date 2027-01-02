use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Idioma {
    En,
    Es,
}

#[derive(Serialize, Deserialize)]
struct Interfaz {
    idioma: Idioma,
}

const SIN_LEER: u8 = 2;

static ACTUAL: AtomicU8 = AtomicU8::new(SIN_LEER);

const INGLES: &[(&str, &str)] = &[
    ("Puerta", "Gate"),
    ("Octavador", "Octaver"),
    ("Compresor", "Compressor"),
    ("Trémolo", "Tremolo"),
    ("Doblador", "Doubler"),
    ("Apertura", "Width"),
    ("Soltura", "Looseness"),
    ("Umbral", "Threshold"),
    ("Liberación", "Release"),
    ("Antisiseo", "De-hiss"),
    ("Tipo", "Type"),
    ("Voz 1", "Voice 1"),
    ("Voz 2", "Voice 2"),
    ("Nivel", "Level"),
    ("Nivel 1", "Level 1"),
    ("Nivel 2", "Level 2"),
    ("Original", "Dry"),
    ("Ganancia", "Gain"),
    ("Tono", "Tone"),
    ("Mezcla", "Mix"),
    ("Graves", "Bass"),
    ("Medios", "Mids"),
    ("Agudos", "Treble"),
    ("Ataque", "Attack"),
    ("Velocidad", "Rate"),
    ("Profundidad", "Depth"),
    ("Realimentación", "Feedback"),
    ("Forma", "Shape"),
    ("Tiempo", "Time"),
    ("Repeticiones", "Repeats"),
    ("Tamaño", "Size"),
    ("Amortiguación", "Damping"),
    ("Brillo", "Shimmer"),
    ("Distorsión", "Distortion"),
    ("Seno", "Sine"),
    ("Cuadrada", "Square"),
    ("Poli", "Poly"),
    ("Cinta", "Tape"),
    ("Reversa", "Reverse"),
    ("Modulado", "Mod"),
    ("Modulada", "Mod"),
    ("Sala", "Room"),
    ("Placa", "Plate"),
    ("Resorte", "Spring"),
    ("Unísono", "Unison"),
    ("2ª menor", "Minor 2nd"),
    ("2ª mayor", "Major 2nd"),
    ("3ª menor", "Minor 3rd"),
    ("3ª mayor", "Major 3rd"),
    ("Cuarta", "Fourth"),
    ("Tritono", "Tritone"),
    ("Quinta", "Fifth"),
    ("6ª menor", "Minor 6th"),
    ("6ª mayor", "Major 6th"),
    ("7ª menor", "Minor 7th"),
    ("7ª mayor", "Major 7th"),
    ("Octava", "Octave"),
    ("8ª+2ªm", "Oct+m2"),
    ("8ª+2ª", "Oct+M2"),
    ("8ª+3ªm", "Oct+m3"),
    ("8ª+3ª", "Oct+M3"),
    ("8ª+4ª", "Oct+4th"),
    ("8ª+trit.", "Oct+trit."),
    ("8ª+5ª", "Oct+5th"),
    ("8ª+6ªm", "Oct+m6"),
    ("8ª+6ª", "Oct+M6"),
    ("8ª+7ªm", "Oct+m7"),
    ("8ª+7ª", "Oct+M7"),
    ("2 octavas", "2 octaves"),
    ("Blues de medianoche", "Midnight Blues"),
    ("Overdrive suave con reverb de resorte", "Soft overdrive with spring reverb"),
    ("Funk de banqueta", "Sidewalk Funk"),
    ("Limpio con ataque y un phaser lento", "Snappy clean tone with a slow phaser"),
    ("Marea", "Tide"),
    ("Ambiente con delay y reverb modulados", "Ambience with modulated delay and reverb"),
    ("Toro de bronce", "Bronze Bull"),
    ("Metal apretado para riffs con la palma", "Tight metal for palm-muted riffs"),
    ("Sombrero de Copa", "Top Hat"),
    ("Distorsión con medios al frente para solos y riffs", "Mid-forward distortion for solos and riffs"),
    ("Funk Cósmico", "Cosmic Funk"),
    ("Bajo apretado y brillante con un phaser lento", "Tight, bright bass with a slow phaser"),
    ("Bajo Eléctrico", "Electric Bass"),
    ("Bajo firme y redondo, listo para tocar", "Firm, round bass, ready to play"),
    ("Clásico", "Classic"),
    ("Abierto", "Open"),
    ("Brillante", "Bright"),
    ("Rockero", "Rock"),
    ("Moderno", "Modern"),
    ("Bajo clásico", "Classic bass"),
    ("Con pegada", "Punchy"),
    ("Redondo", "Round"),
    ("Guitarra", "Guitar"),
    ("Bajo", "Bass"),
    ("Configuración", "Settings"),
    ("Recargar presets", "Reload presets"),
    ("Preset nuevo", "New preset"),
    ("Afinador", "Tuner"),
    ("Entrada", "Input"),
    ("Salida", "Output"),
    ("Mudo", "Muted"),
    ("Silenciar", "Mute"),
    ("Sin preset", "No preset"),
    ("Guardar", "Save"),
    ("Crea uno con +", "Create one with +"),
    ("Mi sonido", "My sound"),
    ("Tarjeta de la laptop", "Built-in audio"),
    ("Retraso aproximado: {total} ms (entrada {entrada}, salida {salida})", "Approximate latency: {total} ms (input {entrada}, output {salida})"),
    ("Guarda \"{nombre}\" primero, o pulsa Recargar para descartarlo", "Save \"{nombre}\" first, or press Reload to discard it"),
    ("Hay 1 preset sin guardar, pulsa otra vez para descartarlo", "1 unsaved preset, press again to discard it"),
    ("Hay {n} presets sin guardar, pulsa otra vez para descartarlos", "{n} unsaved presets, press again to discard them"),
    ("Llegaste al límite de {n} presets", "You reached the limit of {n} presets"),
    ("No se pudo guardar", "Could not save"),
    ("No se pudo guardar el icono", "Could not save the icon"),
    ("No se pudo crear el preset", "Could not create the preset"),
    ("No se pudo agregar el preset", "Could not add the preset"),
    ("No se pudo renombrar", "Could not rename"),
    ("Oráculo", "Oracle"),
    ("Voz del Oráculo", "Voice of the Oracle"),
    ("Armarlo a mano", "Build it by hand"),
    ("Surf con mucho eco", "Surf with lots of echo"),
    ("Cancelar", "Cancel"),
    ("Pedir", "Ask"),
    ("Pensando… {n} s", "Thinking… {n} s"),
    ("Buscando IA…", "Looking for AI…"),
    ("Sin IA. Configúrala aquí", "No AI. Set it up here"),
    ("Buscando IA local…", "Looking for local AI…"),
    ("No hay IA local", "No local AI"),
    ("Con API key", "With an API key"),
    ("Otro", "Other"),
    ("Pegar", "Paste"),
    ("Copiar", "Copy"),
    ("No hay texto para pegar", "There is no text to paste"),
    ("No pude leer el portapapeles", "Could not read the clipboard"),
    ("Modelo", "Model"),
    ("Busca entre {n} modelos", "Search {n} models"),
    ("Probar", "Test"),
    ("Probando…", "Testing…"),
    ("Lista, {n} s", "Ready, {n} s"),
    ("El Oráculo no respondió", "The Oracle did not answer"),
    ("El modelo no siguió las instrucciones", "The model did not follow the instructions"),
    ("Respuesta ilegible", "Unreadable answer"),
    ("El servicio respondió", "The service answered"),
    ("Ollama respondió", "Ollama answered"),
    ("Ollama no responde", "Ollama is not responding"),
    ("Ollama no devolvió texto", "Ollama returned no text"),
    ("respuesta de Ollama ilegible", "unreadable answer from Ollama"),
    ("el modelo no devolvió JSON válido", "the model did not return valid JSON"),
    ("Se agotó el tiempo de espera", "Timed out"),
    ("La clave no funciona", "The key does not work"),
    ("Ese modelo no existe", "That model does not exist"),
    ("Sin saldo o demasiadas peticiones", "Out of credit or too many requests"),
    ("No hay conexión", "No connection"),
    ("La dirección debe empezar con https", "The address must start with https"),
    ("Interfaz desconectada", "Audio interface disconnected"),
    ("Entrada desconectada", "Input disconnected"),
    ("Salida desconectada", "Output disconnected"),
    ("No pude abrir la salida", "Could not open the output"),
    ("No pude abrir la entrada", "Could not open the input"),
    ("No pude abrir la entrada, revisa el permiso del micrófono", "Could not open the input, check the microphone permission"),
    ("Elige la entrada de tu guitarra", "Choose your guitar input"),
    ("Elige por dónde quieres escuchar", "Choose where you want to listen"),
    ("No llega sonido, revisa el micrófono en Windows", "No sound coming in, check the microphone in Windows"),
    ("No llega sonido, revisa el permiso del micrófono", "No sound coming in, check the microphone permission"),
    ("No llega sonido de la entrada", "No sound from the input"),
    ("No pude conectar", "Could not connect"),
    ("El aparato no tiene puertos", "The device has no ports"),
    ("No encuentro pw-link", "Could not find pw-link"),
    ("PipeWire no disponible", "PipeWire is not available"),
];

fn archivo() -> std::path::PathBuf {
    crate::solo::carpeta_config().join("interfaz.json")
}

fn del_sistema(variables: [Option<String>; 3]) -> Idioma {
    match variables.into_iter().flatten().find(|v| !v.is_empty()) {
        Some(v) if v.to_lowercase().starts_with("es") => Idioma::Es,
        _ => Idioma::En,
    }
}

fn inicial() -> Idioma {
    if cfg!(test) {
        return if std::env::var_os("MUSA_INGLES").is_some() { Idioma::En } else { Idioma::Es };
    }
    std::fs::read_to_string(archivo())
        .ok()
        .and_then(|texto| serde_json::from_str::<Interfaz>(&texto).ok())
        .map_or_else(|| del_sistema(["LC_ALL", "LC_MESSAGES", "LANG"].map(|v| std::env::var(v).ok())), |i| i.idioma)
}

pub fn actual() -> Idioma {
    match ACTUAL.load(Ordering::Relaxed) {
        0 => Idioma::En,
        1 => Idioma::Es,
        _ => {
            let idioma = inicial();
            ACTUAL.store(idioma as u8, Ordering::Relaxed);
            idioma
        }
    }
}

pub fn cambiar(idioma: Idioma) -> std::io::Result<()> {
    ACTUAL.store(idioma as u8, Ordering::Relaxed);
    let ruta = archivo();
    if let Some(carpeta) = ruta.parent() {
        std::fs::create_dir_all(carpeta)?;
    }
    std::fs::write(ruta, serde_json::to_string(&Interfaz { idioma })?)
}

fn buscar(texto: &str) -> Option<&'static str> {
    INGLES.iter().find(|(es, _)| *es == texto).map(|(_, en)| *en)
}

pub fn tr(texto: &str) -> &str {
    match actual() {
        Idioma::Es => texto,
        Idioma::En => buscar(texto).unwrap_or(texto),
    }
}

fn al_ingles(texto: &str) -> String {
    if let Some(en) = buscar(texto) {
        return en.into();
    }
    if let Some((antes, resto)) = texto.split_once(": ") {
        return format!("{}: {}", al_ingles(antes), al_ingles(resto));
    }
    match texto.rsplit_once(' ').and_then(|(antes, codigo)| Some((buscar(antes)?, codigo))) {
        Some((antes, codigo)) => format!("{antes} {codigo}"),
        None => texto.into(),
    }
}

pub fn traducir(texto: &str) -> String {
    match actual() {
        Idioma::Es => texto.into(),
        Idioma::En => al_ingles(texto),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IGUALES: [&str; 21] = [
        "Overdrive", "EQ", "Chorus", "Flanger", "Phaser", "Delay", "Reverb", "Ratio", "Ping-pong", "Boost", "Crunch", "Fuzz", "Metal", "No", "Sí", "Mono", "Digital",
        "Shimmer", "Off", "Audio", "API key",
    ];

    fn listo(texto: &str) -> bool {
        IGUALES.contains(&texto) || buscar(texto).is_some()
    }

    #[test]
    fn el_catalogo_completo_tiene_ingles() {
        let mut faltan = Vec::new();
        for pedal in musa_catalogo::catalogo() {
            for spec in pedal.params {
                faltan.extend(std::iter::once(spec.nombre).chain(musa_catalogo::opciones(pedal.id, spec.clave).iter().copied()).filter(|n| !listo(n)));
            }
        }
        let gabinetes = musa_catalogo::Gabinete::GUITARRA.into_iter().chain(musa_catalogo::Gabinete::BAJO).chain([musa_catalogo::Gabinete::Apagado]);
        faltan.extend(gabinetes.map(|g| g.nombre()).filter(|n| !listo(n)));
        assert!(faltan.is_empty(), "{faltan:?}");
    }

    #[test]
    fn todo_lo_que_se_dibuja_tiene_ingles() {
        let fuentes = [
            include_str!("gui.rs"),
            include_str!("gui/escena.rs"),
            include_str!("gui/gabinetes.rs"),
            include_str!("gui/oraculo.rs"),
            include_str!("nuevo.rs"),
            include_str!("oraculo.rs"),
        ];
        let usados: Vec<String> = fuentes
            .iter()
            .flat_map(|f| ["tr(\"", "avisar(\"", "Err(\""].map(|marca| f.split(marca).skip(1)).into_iter().flatten())
            .map(|resto| resto.replace("\\\"", "\u{1}").split('"').next().unwrap_or_default().replace('\u{1}', "\""))
            .collect();
        assert!(usados.len() > 25, "{}", usados.len());
        let faltan: Vec<&String> = usados.iter().filter(|t| !listo(t)).collect();
        assert!(faltan.is_empty(), "{faltan:?}");
    }

    #[test]
    fn los_presets_de_fabrica_tienen_ingles() {
        for texto in crate::nuevo::DE_FABRICA {
            let p: musa_catalogo::Preset = serde_json::from_str(texto).unwrap();
            assert!(listo(&p.nombre) && listo(&p.descripcion), "{}", p.nombre);
        }
    }

    #[test]
    fn los_huecos_coinciden_y_nada_se_repite() {
        let huecos = |t: &str| {
            let mut h: Vec<String> = t.split('{').skip(1).filter_map(|r| r.split('}').next()).map(str::to_string).collect();
            h.sort();
            h
        };
        for (i, (es, en)) in INGLES.iter().enumerate() {
            assert_eq!(huecos(es), huecos(en), "{es}");
            assert!(!INGLES[..i].iter().any(|(otro, _)| otro == es), "{es}");
        }
    }

    #[test]
    fn los_errores_conservan_el_detalle() {
        assert_eq!(al_ingles("No se pudo guardar: disco lleno"), "Could not save: disco lleno");
        assert_eq!(al_ingles("No pude conectar: El aparato no tiene puertos"), "Could not connect: The device has no ports");
        assert_eq!(al_ingles("El servicio respondió 503"), "The service answered 503");
        assert_eq!(al_ingles("Mi guitarra"), "Mi guitarra");
    }

    #[test]
    fn el_sistema_decide_la_primera_vez() {
        let con = |v: [&str; 3]| del_sistema(v.map(|x| Some(x.to_string())));
        assert_eq!(con(["", "", "es_MX.UTF-8"]), Idioma::Es);
        assert_eq!(con(["en_US.UTF-8", "", "es_MX.UTF-8"]), Idioma::En);
        assert_eq!(del_sistema([None, None, None]), Idioma::En);
    }
}
