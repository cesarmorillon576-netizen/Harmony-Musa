# Musa sin DAW y presets a mano: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que Musa corra sin DAW con selector de entrada y salida por PipeWire, que se puedan crear presets a mano con un botón Nuevo y un icono dibujado por Musa, y que la app de Qwen pase a llamarse Oráculo.

**Architecture:** el mismo plugin nih-plug se compila además como binario standalone (`musa`, feature `standalone`, backend JACK de PipeWire). La lógica sin interfaz (preset nuevo, nombre libre, icono, puertos de PipeWire, ajustes del modo sin DAW) vive en funciones puras con pruebas. La ventana egui existente solo agrega botones y campos que llaman a esas funciones.

**Tech Stack:** Rust, nih-plug (feature `standalone`), nih_plug_egui, crate `image`, `pw-link`/`pw-jack` de PipeWire.

**Spec:** `docs/superpowers/specs/2026-12-13-musa-sin-daw-y-presets-a-mano-design.md`

## Global Constraints

- Código sin comentarios. Docs del repo en tono neutral (nada de "proyecto escolar" ni menciones a asistentes).
- No hacer commit ni push: César los hace. El paso "Commit" de cada tarea se reemplaza por "dejar los cambios listos y reportar qué archivos cambiaron".
- El hilo de audio no reserva memoria: `cargo test -p musa-plugin` con `assert_no_alloc` debe seguir pasando.
- El formato de un preset hecho a mano es idéntico al de Qwen: `dir_presets()/<carpeta>/preset.json` y `icono.png` de 256×256.
- Un preset es hecho a mano si `peticion_original` está vacía. Nunca se sobrescribe el `icono.png` de un preset de Qwen.
- `MAXIMO_PRESETS = 128`.
- Nombres: la pedalera sin DAW es **Musa** (comando `musa`, `~/.local/bin/musa`, `~/.local/bin/Musa`, entrada «Musa» del menú). La app de Qwen es **Oráculo** (comando `oraculo`, entrada «Oráculo» del menú).
- Preset nuevo: nombre «Mi sonido» (o «Mi sonido 2», «Mi sonido 3»… si ya existe), descripción «Hecho a mano», todos los pedales apagados con los valores por defecto del catálogo excepto la puerta de ruido encendida.
- Los ajustes del modo sin DAW se guardan en `~/.config/musa/solo.json` (respetando `XDG_CONFIG_HOME`).
- El selector de audio solo aparece en el modo sin DAW. Dentro de Reaper la ventana queda igual salvo el botón Nuevo y el campo de nombre.

## Review Focus

1. **La interfaz de audio no está conectada al arrancar Musa:** Musa abre igual, sin entrada, y el selector lo dice. Prueba en la Tarea 5 (`conectar_guardados` con un puerto que no existe devuelve error sin pánico).
2. **`pw-link` no existe o PipeWire no corre:** el selector muestra «PipeWire no disponible» y no truena. Prueba en la Tarea 5 (`parsear_puertos("")` da lista vacía).
3. **Renombrar un preset de Qwen:** cambia el nombre y conserva su `icono.png` byte por byte. Prueba en la Tarea 3.
4. **Llegar a 128 presets y pulsar Nuevo:** no escribe nada y avisa «Llegaste al límite de 128 presets». Prueba en la Tarea 3.
5. **Renombrar a un nombre vacío o solo espacios:** se queda el nombre anterior. Prueba en la Tarea 3.

---

### Task 1: Límite de 128 presets

**Files:**
- Modify: `musa-plugin/src/presets.rs` (constante `MAXIMO_PRESETS`)
- Test: `musa-plugin/src/presets.rs` (módulo de pruebas existente)

**Interfaces:**
- Produces: `MAXIMO_PRESETS: usize = 128`. El rango del parámetro `preset` en `params.rs` ya lo usa.

- [ ] **Step 1: Prueba que falla**

```rust
#[test]
fn fusionar_conserva_hasta_128_presets() {
    let en_disco: Vec<Preset> = (0..130).map(|k| preset_de_prueba(&format!("p{k:03}"))).collect();
    let lista = fusionar(&[], &en_disco);
    assert_eq!(lista.len(), 128);
}
```

Usa el helper de presets de prueba que ya exista en ese módulo, o crea `preset_de_prueba(id: &str) -> Preset` ahí.

- [ ] **Step 2:** `cargo test -p musa-plugin fusionar_conserva` falla (da 32).
- [ ] **Step 3:** cambiar `MAXIMO_PRESETS` a 128.
- [ ] **Step 4:** `cargo test -p musa-plugin` pasa completo.
- [ ] **Step 5:** reportar archivos cambiados.

---

### Task 2: Preset nuevo y nombre libre en el catálogo

**Files:**
- Modify: `musa-catalogo/src/lib.rs`
- Test: `musa-catalogo/tests/catalogo.rs`

**Interfaces:**
- Produces:
  - `pub fn nombre_libre(base: &str, existentes: &[Preset]) -> String`
  - `pub fn preset_nuevo(nombre: String, id: String, creado: String) -> Preset`
  - `pub fn es_hecho_a_mano(preset: &Preset) -> bool`

- [ ] **Step 1: Pruebas que fallan**

```rust
#[test]
fn el_nombre_libre_agrega_numero_si_ya_existe() {
    let uno = preset_nuevo("Mi sonido".into(), "a".into(), "2026-12-13".into());
    assert_eq!(nombre_libre("Mi sonido", &[]), "Mi sonido");
    assert_eq!(nombre_libre("Mi sonido", &[uno.clone()]), "Mi sonido 2");
    let dos = preset_nuevo("Mi sonido 2".into(), "b".into(), "2026-12-13".into());
    assert_eq!(nombre_libre("Mi sonido", &[uno, dos]), "Mi sonido 3");
}

#[test]
fn un_preset_nuevo_solo_trae_la_puerta_encendida() {
    let p = preset_nuevo("Mi sonido".into(), "id".into(), "2026-12-13T10:00:00".into());
    assert!(es_hecho_a_mano(&p));
    assert_eq!(p.descripcion, "Hecho a mano");
    for spec in catalogo() {
        let pedal = &p.pedales[&spec.id];
        assert_eq!(pedal.activo, spec.id == PedalId::Puerta);
        for param in spec.params {
            assert_eq!(pedal.valores[param.clave], param.defecto);
        }
    }
    let texto = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Preset>(&texto).unwrap(), p);
}
```

- [ ] **Step 2:** `cargo test -p musa-catalogo` falla (funciones no definidas).
- [ ] **Step 3:** implementar las tres funciones. `version` igual a la de los presets existentes (la constante o el valor que use `escribir_preset_atomico` / los presets de Qwen). `peticion_original` vacía. `nombre_libre` compara sin distinguir mayúsculas.
- [ ] **Step 4:** `cargo test -p musa-catalogo` pasa.
- [ ] **Step 5:** reportar archivos cambiados.

---

### Task 3: Icono dibujado por Musa, crear y renombrar presets en disco

**Files:**
- Modify: `musa-plugin/src/iconos.rs` (dibujo)
- Create: `musa-plugin/src/nuevo.rs` (operaciones en disco)
- Modify: `musa-plugin/src/lib.rs` (`mod nuevo;`)
- Test: pruebas dentro de `iconos.rs` y `nuevo.rs` (con `tempfile` como dev-dependency de `musa-plugin` si no está)

**Interfaces:**
- Consumes: `nombre_libre`, `preset_nuevo`, `es_hecho_a_mano` (Tarea 2), `MAXIMO_PRESETS` (Tarea 1), `musa_catalogo::{slug, escribir_preset_atomico, listar_presets}`.
- Produces:
  - `pub fn dibujar(nombre: &str) -> image::RgbImage` en `iconos.rs` (256×256)
  - `pub fn crear(dir: &Path, existentes: &[Preset]) -> Result<(PathBuf, Preset), String>` en `nuevo.rs`: elige nombre libre, carpeta sin chocar con otra, escribe `preset.json` e `icono.png`.
  - `pub fn renombrar(carpeta: &Path, preset: &mut Preset, nombre: &str) -> Result<(), String>`: cambia `nombre`, escribe el preset y redibuja el icono solo si es hecho a mano. La carpeta no se mueve.
  - `pub fn completar_iconos(dir: &Path)`: dibuja `icono.png` a los presets que no tengan.

Estilo del icono: fondo negro, motivo en terracota (los colores de la paleta de `gui.rs`), anillo de greca en el borde. Un hash estable del nombre elige el motivo entre al menos cuatro (lira, ánfora, ola, sol) y una variación (rotación o detalle). El dibujo concreto queda al implementador.

- [ ] **Step 1: Pruebas que fallan**

```rust
#[test]
fn el_icono_es_estable_y_cambia_con_el_nombre() {
    let a = dibujar("Mi sonido");
    assert_eq!(a.dimensions(), (256, 256));
    assert_eq!(a, dibujar("Mi sonido"));
    assert_ne!(a, dibujar("Fuego negro"));
}

#[test]
fn crear_escribe_preset_e_icono_con_nombre_libre() {
    let dir = tempfile::tempdir().unwrap();
    let (carpeta, p) = crear(dir.path(), &[]).unwrap();
    assert_eq!(p.nombre, "Mi sonido");
    assert_eq!(musa_catalogo::leer_preset(&carpeta.join("preset.json")).unwrap(), p);
    assert!(carpeta.join("icono.png").exists());
    let (_, segundo) = crear(dir.path(), &[p]).unwrap();
    assert_eq!(segundo.nombre, "Mi sonido 2");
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
    assert_eq!(std::fs::read(carpeta.join("icono.png")).unwrap(), b"fastsd");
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
    completar_iconos(dir.path());
    assert!(carpeta.join("icono.png").exists());
}
```

- [ ] **Step 2:** `cargo test -p musa-plugin iconos nuevo` falla.
- [ ] **Step 3:** implementar `dibujar`, `crear`, `renombrar` y `completar_iconos`. `crear` usa `uuid` o el generador de id que ya use la app (si no hay ninguno en el plugin, un id a partir de la hora y un contador basta). `creado` con el mismo formato que los presets de Qwen.
- [ ] **Step 4:** `cargo test -p musa-plugin` pasa completo.
- [ ] **Step 5:** reportar archivos cambiados.

---

### Task 4: Botón Nuevo y nombre editable en la ventana

**Files:**
- Modify: `musa-plugin/src/gui.rs` (`vista`, `panel_edicion`, `EstadoGui::recargar`)

**Interfaces:**
- Consumes: `nuevo::{crear, renombrar, completar_iconos}` (Tarea 3), `EstadoGui::{recargar, avisar, carpeta}`, `recargar_presets`.

- [ ] **Step 1:** en la cabecera de `vista`, botón **Nuevo** a la izquierda de Recargar. Al pulsarlo: `crear(&dir_presets(), &presets)`. Si da error, `gui.avisar(error)`. Si sale bien: `gui.recargar(...)`, elegir el preset nuevo con `setter.set_parameter(&params.preset, indice)` (el mismo patrón de las líneas ~474) y abrir el panel de edición en la puerta (`gui.editando = Some(PedalId::Puerta)`). La cabecera mide 230 px: ensancharla para que quepan los tres botones.
- [ ] **Step 2:** en `panel_edicion`, un campo de texto con el nombre del preset activo. Al confirmar (Enter o perder foco) con un nombre distinto: `renombrar(&gui.carpeta(preset), &mut copia, &texto)`, actualizar `params.presets` y recargar el icono del carrusel (`gui.iconos.remove(&id)`).
- [ ] **Step 3:** en `EstadoGui::recargar`, llamar `completar_iconos(&dir_presets())` antes de leer las rutas de los iconos.
- [ ] **Step 4:** cambiar el texto «Elige un preset o genera uno nuevo con la app» por «Elige un preset, crea uno con Nuevo o pídelo al Oráculo».
- [ ] **Step 5:** `cargo test -p musa-plugin` pasa, `cargo xtask bundle musa-plugin --release` compila. Prueba manual en Reaper: Nuevo crea «Mi sonido» con la puerta encendida, se oye, renombrar actualiza el carrusel, Guardar escribe el preset.
- [ ] **Step 6:** reportar archivos cambiados.

---

### Task 5: Musa sin DAW: binario, ajustes guardados y selector de audio

**Files:**
- Modify: `musa-plugin/Cargo.toml` (feature `standalone` y `[[bin]]`)
- Create: `musa-plugin/src/bin/musa.rs`
- Create: `musa-plugin/src/solo.rs` (ajustes guardados y puertos de PipeWire)
- Modify: `musa-plugin/src/lib.rs` (`pub struct Musa` visible para el binario, `mod solo;`)
- Modify: `musa-plugin/src/gui.rs` (selector y restaurar ajustes)

**Interfaces:**
- Produces:
  - Feature `standalone = ["nih_plug/standalone"]` y `[[bin]] name = "musa", path = "src/bin/musa.rs", required-features = ["standalone"]`.
  - `musa.rs`: pone `MUSA_SOLO=1` en el entorno y llama `nih_export_standalone::<musa_plugin::Musa>()`.
  - `pub fn es_solo() -> bool` (lee `MUSA_SOLO`).
  - `#[derive(Serialize, Deserialize, Default)] pub struct AjustesSolo { entrada_db: f32, gabinete: bool, preset: i32, entrada: Option<String>, salida: Option<String> }` con `pub fn leer() -> AjustesSolo` y `pub fn guardar(&self)` en `~/.config/musa/solo.json`.
  - `pub fn parsear_puertos(texto: &str) -> Vec<String>` (salida de `pw-link -o` o `pw-link -i`: una línea por puerto, ignorando las líneas con sangría que listan conexiones).
  - `pub fn puertos(capturas: bool) -> Vec<String>` (ejecuta `pw-link -o` o `-i`; vacío si falla).
  - `pub fn conectar(origen: &str, destino: &str) -> Result<(), String>` y `pub fn desconectar(origen: &str, destino: &str)`.

- [ ] **Step 1: Pruebas que fallan** (en `solo.rs`)

```rust
#[test]
fn parsear_puertos_ignora_las_conexiones() {
    let texto = "Family 17h:capture_FL\n  |-> Harmony Musa:in_1\nFamily 17h:capture_FR\n";
    assert_eq!(parsear_puertos(texto), vec!["Family 17h:capture_FL", "Family 17h:capture_FR"]);
    assert!(parsear_puertos("").is_empty());
}

#[test]
fn los_ajustes_sobreviven_un_reinicio() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", dir.path());
    let a = AjustesSolo { entrada_db: 10.0, gabinete: false, preset: 3, entrada: Some("x:capture_FL".into()), salida: None };
    a.guardar();
    let b = AjustesSolo::leer();
    assert_eq!((b.entrada_db, b.gabinete, b.preset, b.entrada), (10.0, false, 3, a.entrada));
}

#[test]
fn conectar_a_un_puerto_que_no_existe_da_error_sin_panico() {
    assert!(conectar("no-existe:capture", "tampoco:in").is_err());
}
```

- [ ] **Step 2:** `cargo test -p musa-plugin solo` falla.
- [ ] **Step 3:** implementar `solo.rs` y el binario. Comprobar en la máquina los nombres reales de los puertos del cliente JACK de Musa con `pw-link -i` mientras corre (`pw-jack target/release/musa -b jack`), y usar esos nombres para conectar la entrada elegida a la entrada de Musa y la salida de Musa a la salida elegida.
- [ ] **Step 4:** en `gui.rs`, solo si `es_solo()`:
  - en el primer cuadro, leer `AjustesSolo` y fijar `entrada`, `gabinete` y `preset` con el `setter`, y conectar la entrada y salida guardadas (si fallan, aviso en la ventana);
  - en la zona izquierda de la cabecera, dos menús **Entrada ▾** y **Salida ▾** con `puertos(true)` y `puertos(false)`. Elegir desconecta la conexión anterior, conecta la nueva y guarda. Si la lista sale vacía: «PipeWire no disponible». Si el puerto guardado no aparece: «Interfaz desconectada»;
  - guardar `AjustesSolo` cuando cambien la entrada, el gabinete o el preset.
- [ ] **Step 5:** `cargo test -p musa-plugin` y `cargo build --release -p musa-plugin --features standalone --bin musa` pasan. Prueba manual: `pw-jack target/release/musa -b jack` abre la ventana, se elige la iRig como entrada, se oye la guitarra, al cerrar y abrir recuerda entrada, salida, ganancia, gabinete y preset. Dentro de Reaper no aparece el selector.
- [ ] **Step 6:** reportar archivos cambiados.

---

### Task 6: Lanzadores, Oráculo e instalador

**Files:**
- Modify: `scripts/musa` (lanza la pedalera)
- Create: `scripts/oraculo` (lanza la app de Qwen, contenido del `scripts/musa` actual)
- Create: `scripts/musa.desktop`, `scripts/oraculo.desktop` (reemplazan `scripts/harmony-musa.desktop`)
- Modify: `instalar.sh`, `README.md`, títulos visibles de la app en `musa-app/src/` («Oráculo»)

**Interfaces:**
- Consumes: binario `target/release/musa` (Tarea 5).

- [ ] **Step 1:** `scripts/musa` ejecuta `pw-jack "$raiz/target/release/musa" -b jack` con el mismo patrón de `setsid` y log (`/tmp/musa.log`). Si el binario falta, el mensaje dice cómo compilarlo.
- [ ] **Step 2:** `scripts/oraculo` es el lanzador actual de la app con log `/tmp/oraculo.log`. Los `.desktop`: «Musa» (comentario «Pedalera de guitarra») y «Oráculo» (comentario «Crea presets de Musa con IA local»), ambos con el icono existente.
- [ ] **Step 3:** `instalar.sh`: compila también `cargo build --release -p musa-plugin --features standalone --bin musa`, enlaza `musa`, `Musa` y `oraculo` en `~/.local/bin`, instala los dos `.desktop` y borra el viejo `~/.local/share/applications/harmony-musa.desktop`. Los mensajes finales nombran Musa y Oráculo.
- [ ] **Step 4:** el título de la ventana y el encabezado de la app dicen «Oráculo». README: sección nueva «Sin DAW» (cómo se abre, selector, dónde guarda los ajustes) y «Presets a mano» (Nuevo, nombre, icono), y la app renombrada a Oráculo en todo el texto.
- [ ] **Step 5:** `bash -n instalar.sh scripts/musa scripts/oraculo` sin errores. `./instalar.sh` corre completo. `musa` abre la pedalera y `oraculo` la app. `cargo test --workspace` pasa.
- [ ] **Step 6:** reportar archivos cambiados.
