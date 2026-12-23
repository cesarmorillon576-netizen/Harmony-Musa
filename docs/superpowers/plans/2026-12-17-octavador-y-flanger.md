# Octavador y flanger — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sumar a Musa un octavador con dos voces de intervalo ajustable (tipo Mono/Poli) y un flanger, integrados en catálogo, cadena, GUI y Oráculo.

**Architecture:**
- Los dos pedales son `impl Pedal` nuevos en `musa-plugin/src/dsp/`.
- Se registran en `musa-catalogo` (`PedalId`, `ORDEN_CADENA`, `CATALOGO`), y todo lo que recorre `ORDEN_CADENA` los toma solo.
- Los presets viejos los reciben apagados vía `validar`.

**Tech Stack:** Rust, nih-plug, egui. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-17-octavador-y-flanger-design.md`

## Global Constraints

- **Lo que no se toca:**
  - César hace los commits. No hacer commit ni push. Los pasos "Commit" de este plan se sustituyen por dejar el árbol listo.
  - Sin dependencias nuevas.
  - Sin latencia que se sienta: grano del modo Poli ≤ 30 ms.
- **Estilo:**
  - Código sin comentarios ni doc comments.
  - Texto de interfaz en español y sin punto y coma.
- **Orden de la cadena:** Puerta → Octavador → Overdrive → Compresor → EQ → Chorus → Flanger → Phaser → Trémolo → Delay → Reverb. `PEDALES = 11`.
- **Rendimiento:** `cadena_completa_rendimiento` (ignorado, se corre a mano) sigue < 1.5 s por 10 s de audio.
- **Claves exactas:**
  - Octavador: `tipo` 0..1 def 0 discreto, `intervalo_1` -24..24 def -12, `nivel_1` 0..1 def 0.7, `intervalo_2` -24..24 def 12, `nivel_2` 0..1 def 0, `directo` 0..1 def 1.
  - Flanger: `velocidad_hz` 0.05..5 def 0.3, `profundidad` 0..1 def 0.7, `realimentacion` 0..0.9 def 0.5, `mezcla` 0..1 def 0.5.
- **Interfaz de los intervalos:** `intervalo_*` NO son `discreto`. Usan barra con paso 1 y el DSP redondea.

## Review Focus

1. **Cambiar Tipo Mono↔Poli o mover el intervalo mientras suena.** No debe haber golpe ni chasquido fuerte. Prueba `cambiar_tipo_no_da_golpe` en la tarea 3.
2. **Realimentación del flanger en 0.9 con ruido fuerte durante segundos.** La salida debe quedar acotada, sin NaN ni crecer sin fin. Prueba `realimentacion_maxima_acotada` en la tarea 2.
3. **Silencio de entrada en modo Mono.** El flip-flop no debe zumbar solo con ruido de fondo, porque su salida va por la envolvente. Prueba `mono_en_silencio_calla` en la tarea 3.
4. **Preset viejo sin los pedales nuevos.** Debe cargar con ambos apagados y valores por defecto. Lo cubre `validar_rellena_faltantes_y_quita_desconocidos`, que recorre `ORDEN_CADENA`. Verificar que sigue pasando.
5. **Intervalo 0 con nivel alto en Poli.** Debe sonar como la señal original, sin trémolo de los granos. Prueba `poli_unisono_no_tiembla` en la tarea 3.

---

### Task 1: Registrar los dos pedales en catálogo, GUI, parámetros y Oráculo

**Files:**
- Modify: `musa-catalogo/src/lib.rs`
  - `PedalId`, `PEDALES`, `ORDEN_CADENA`, `CATALOGO`;
  - `opciones` (agrega `"tipo" => &["Mono", "Poli"]`);
  - `formatear_valor` (rama para claves que empiezan con `intervalo`).
- Modify: `musa-catalogo/tests/catalogo.rs` (prueba de formato de intervalo).
- Modify: `musa-plugin/src/ajustes.rs`:
  - `paso`: claves `intervalo*` → 1.0;
  - en `formatos_legibles` agrega `tipo` y `intervalo_1`.
- Modify: `musa-plugin/src/params.rs`: `modo_octavador`, `modo_flanger` con ids `"modo_octavador"` y `"modo_flanger"`, nombres "Octavador" y "Flanger", más el `match` de `modo`.
- Modify: `musa-plugin/src/gui.rs`: `NOMBRES_PEDALES` en orden nuevo, con "Octavador" y "Flanger".
- Modify: `musa-app/src/prompt.rs`:
  - "los 9 pedales" pasa a `{PEDALES}` interpolado;
  - el ejemplo JSON agrega `"octavador":{"activo":false}` y `"flanger":{"activo":false}` en orden;
  - guía nueva: `- grave/sintetizado o bajo: octavador tipo 0, intervalo_1 -12 nivel_1 0.7.` y `- jet/metálico: flanger realimentacion 0.6-0.8, velocidad 0.2-0.5.`

**Interfaces:**
- Produces:
  - `PedalId::Octavador` y `PedalId::Flanger`, que serializan `"octavador"` y `"flanger"`;
  - `PEDALES == 11`;
  - `opciones("tipo") == ["Mono", "Poli"]`;
  - `formatear_valor(spec intervalo, v)`.

- [ ] **Step 1: Write the failing test** in `musa-catalogo/tests/catalogo.rs`

```rust
#[test]
fn intervalos_con_nombre_musical() {
    let p = spec(PedalId::Octavador).params.iter().find(|p| p.clave == "intervalo_1").unwrap();
    assert_eq!(formatear_valor(p, -12.0), "-12 octava ↓");
    assert_eq!(formatear_valor(p, 7.0), "+7 quinta ↑");
    assert_eq!(formatear_valor(p, -5.0), "-5 cuarta ↓");
    assert_eq!(formatear_valor(p, 0.0), "0 unísono");
    assert_eq!(formatear_valor(p, 2.0), "+2 ↑");
    assert_eq!(formatear_valor(p, 24.0), "+24 2 octavas ↑");
    assert_eq!(formatear_valor(p, 6.6), "+7 quinta ↑");
}
```

Nombres por `|n| % 12` y `|n|`:
- `0` → "unísono" si n == 0, "octava" si |n| == 12, "2 octavas" si |n| == 24;
- `3` → "3ª menor", `4` → "3ª mayor", `5` → "cuarta", `7` → "quinta", `8` → "6ª menor", `9` → "6ª mayor";
- el resto, solo el número y la flecha.

Formato: `"{n:+}"` salvo 0, luego un espacio, el nombre si hay, un espacio y `↑` o `↓`. El 0 queda como "0 unísono", sin flecha.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p musa-catalogo intervalos_con_nombre_musical`
Expected: FAIL. No compila: `no variant Octavador`.

- [ ] **Step 3: Implement**
  - Agregar las variantes, el orden, los `PedalSpec` con las claves y rangos de Global Constraints, `opciones("tipo")` y la rama de `formatear_valor`.
  - Descripciones de interfaz, sin punto y coma:
    - Octavador: "Suma voces más graves o más agudas que tu nota. Mono es gordo y sintetizado, Poli aguanta acordes".
    - Flanger: "Barrido metálico tipo jet que sube y baja".
  - Las demás piezas de la lista Files, en el mismo paso, para que el workspace compile.
  - `Cadena::completa` no cambia aún: los eslabones nuevos quedan en `PasaTodo`.

- [ ] **Step 4: Run tests**

Run: `cargo test --workspace 2>&1 | grep -E "test result|FAILED|panicked"`
Expected: todas `ok`, incluidas `todo_discreto_tiene_una_etiqueta_por_valor` (`tipo` tiene 2 etiquetas), `la_barra_recorre_todo_el_rango`, `esquema_pide_decidir_cada_pedal` (11) y `catalogo_tiene_todos_los_pedales_en_orden`.

### Task 2: Flanger

**Files:**
- Create: `musa-plugin/src/dsp/flanger.rs`
- Modify: `musa-plugin/src/dsp/mod.rs` (`pub mod flanger;`)
- Modify: `musa-plugin/src/dsp/cadena.rs` (`Cadena::completa` pone `Flanger::default()`)

**Interfaces:**
- Consumes: `PedalId::Flanger` (tarea 1); `chorus::leer_interpolado(linea, escritura, retardo)`; `Rampa`; `valor`.
- Produces: `pub struct Flanger` con `Default` e `impl Pedal`.

**Diseño:**
- Línea por canal de 8 ms + margen.
- El retardo barre entre `0.5 + 7.5 * profundidad * lfo` ms, con el LFO seno desfasado π/2 entre canales como en el chorus.
- Realimentación: `entrada + tanh(realimentacion * mojado)` se escribe en la línea.
- Mezcla con `Rampa` para `profundidad`, `realimentacion` y `mezcla`.

- [ ] **Step 1: Write the failing tests** en `flanger.rs` (`mod tests`, usa `crate::dsp::pruebas::*`)

```rust
const TIPICO: &[(&str, f32)] = &[("velocidad_hz", 0.3), ("profundidad", 0.7), ("realimentacion", 0.5), ("mezcla", 0.5)];

#[test]
fn mezcla_cero_es_identidad() {
    comprobar_identidad(&mut Flanger::default(), &[("velocidad_hz", 1.0), ("profundidad", 1.0), ("realimentacion", 0.9), ("mezcla", 0.0)]);
}

#[test]
fn estable_con_ruido() { comprobar_estable(&mut Flanger::default(), TIPICO); }

#[test]
fn sin_asignaciones_en_procesar() { comprobar_sin_asignaciones(&mut Flanger::default(), TIPICO); }

#[test]
fn flanger_modifica_la_senal() {
    let fs = 48_000.0;
    let mut pedal = Flanger::default();
    listo(&mut pedal, fs, TIPICO);
    let original = ruido(9600, 7);
    let (mut izq, mut der) = (original.clone(), original.clone());
    procesar(&mut pedal, &mut izq, &mut der, 64);
    let diferencia: f32 = izq.iter().zip(&original).map(|(a, b)| (a - b).abs()).sum();
    assert!(diferencia > 10.0);
    assert_ne!(izq, der);
}

#[test]
fn realimentacion_maxima_acotada() {
    let fs = 48_000.0;
    let mut pedal = Flanger::default();
    listo(&mut pedal, fs, &[("velocidad_hz", 0.1), ("profundidad", 1.0), ("realimentacion", 0.9), ("mezcla", 1.0)]);
    let (mut izq, mut der) = (ruido(fs as usize * 5, 3), ruido(fs as usize * 5, 4));
    procesar(&mut pedal, &mut izq, &mut der, 256);
    assert!(izq.iter().chain(&der).all(|x| x.is_finite() && x.abs() < 4.0), "pico {}", pico(&izq));
}
```

- [ ] **Step 2:** `cargo test -p musa-plugin flanger` → FAIL. No compila: falta `Flanger`.
- [ ] **Step 3:** Implementar `Flanger` y registrarlo en `mod.rs` y `Cadena::completa`.
- [ ] **Step 4:** `cargo test -p musa-plugin flanger` → 5 passed.

### Task 3: Octavador

**Files:**
- Create: `musa-plugin/src/dsp/octavador.rs`
- Modify: `musa-plugin/src/dsp/mod.rs` (`pub mod octavador;`)
- Modify: `musa-plugin/src/dsp/cadena.rs` (`Cadena::completa` pone `Octavador::default()`)

**Interfaces:**
- Consumes: `PedalId::Octavador`, `biquad` (los filtros que exporte el módulo), `Rampa`, `valor`, `leer_interpolado`.
- Produces: `pub struct Octavador` con `Default` e `impl Pedal`.

**Diseño:**
- **Cadena procesa en mono:** izq == der al entrar. Procesar el canal izquierdo y copiar a la derecha.
- **Mono, octavas abajo:**
  - Pasa-bajos de unos 500 Hz + pasa-altos de unos 70 Hz para seguir la fundamental.
  - Flip-flop por cruce por cero ascendente con histéresis. La histéresis es relativa a la envolvente, con un piso absoluto alrededor de -60 dBFS.
  - El primer flip-flop da f/2. Un segundo flip-flop, que cambia en cada flanco del primero, da f/4.
  - La cuadrada se multiplica por la envolvente (seguidor de picos, ataque ~2 ms, liberación ~60 ms) y pasa por un pasa-bajos de unos 1.2 kHz.
- **Mono, octavas arriba:**
  - `|x|` sobre la señal filtrada y un bloqueador DC (pasa-altos de ~20 Hz) dan +12.
  - Rectificar otra vez da +24.
- **Mono, intervalos:** cada voz redondea su intervalo a la octava más cercana: -24, -12, 0, 12 o 24. 0 = señal filtrada sin cambio.
- **Poli:**
  - Por voz, dos cabezas sobre una línea de retardo de 30 ms, desfasadas medio grano y con ventana senoidal².
  - La cabeza avanza `1 - 2^(intervalo/12)` muestras de retardo por muestra.
  - Con intervalo 0 la voz es la entrada directa, sin granos.
- **Salida:** `directo * x + nivel_1 * voz1 + nivel_2 * voz2`. Los niveles van con `Rampa`.
- **Cambio de tipo:** fundido de unos 20 ms entre la salida vieja y la nueva. Se procesan ambos tipos durante el fundido.

- [ ] **Step 1: Write the failing tests** en `octavador.rs`

```rust
const TIPICO: &[(&str, f32)] = &[("tipo", 0.0), ("intervalo_1", -12.0), ("nivel_1", 0.7), ("intervalo_2", 12.0), ("nivel_2", 0.3), ("directo", 1.0)];

fn energia_en(senal: &[f32], frecuencia: f32, fs: f32) -> f32 {
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (n, x) in senal.iter().enumerate() {
        let w = std::f32::consts::TAU * frecuencia * n as f32 / fs;
        re += x * w.cos();
        im += x * w.sin();
    }
    (re * re + im * im).sqrt() / senal.len() as f32
}

fn pasar(pares: &[(&str, f32)], entrada: &[f32]) -> Vec<f32> {
    let mut pedal = Octavador::default();
    listo(&mut pedal, 48_000.0, pares);
    let (mut izq, mut der) = (entrada.to_vec(), entrada.to_vec());
    procesar(&mut pedal, &mut izq, &mut der, 64);
    izq
}

#[test]
fn solo_directo_es_identidad() {
    comprobar_identidad(&mut Octavador::default(), &[("nivel_1", 0.0), ("nivel_2", 0.0), ("directo", 1.0)]);
}

#[test]
fn estable_con_ruido() {
    comprobar_estable(&mut Octavador::default(), TIPICO);
    comprobar_estable(&mut Octavador::default(), &[("tipo", 1.0), ("intervalo_1", -12.0), ("nivel_1", 0.7), ("intervalo_2", 7.0), ("nivel_2", 0.5), ("directo", 1.0)]);
}

#[test]
fn sin_asignaciones_en_procesar() {
    comprobar_sin_asignaciones(&mut Octavador::default(), TIPICO);
    comprobar_sin_asignaciones(&mut Octavador::default(), &[("tipo", 1.0), ("nivel_1", 0.7), ("nivel_2", 0.5)]);
}

#[test]
fn mono_saca_la_octava_de_abajo() {
    let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
    let salida = pasar(&[("tipo", 0.0), ("intervalo_1", -12.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)], &entrada);
    let cola = &salida[9_600..];
    assert!(energia_en(cola, 110.0, 48_000.0) > 4.0 * energia_en(cola, 220.0, 48_000.0));
}

#[test]
fn mono_redondea_a_octavas() {
    let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
    let base = &[("tipo", 0.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)];
    let con = |i: f32| pasar(&[base as &[_], &[("intervalo_1", i)]].concat(), &entrada);
    assert_eq!(con(-10.0), con(-12.0));
}

#[test]
fn poli_saca_la_quinta() {
    let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
    let salida = pasar(&[("tipo", 1.0), ("intervalo_1", 7.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)], &entrada);
    let cola = &salida[9_600..];
    assert!(energia_en(cola, 329.6, 48_000.0) > 4.0 * energia_en(cola, 220.0, 48_000.0));
}

#[test]
fn poli_unisono_no_tiembla() {
    let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
    let salida = pasar(&[("tipo", 1.0), ("intervalo_1", 0.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)], &entrada);
    for (a, b) in salida[4_800..].iter().zip(&entrada[4_800..]) {
        assert!((a - b).abs() < 1e-3);
    }
}

#[test]
fn mono_en_silencio_calla() {
    let entrada: Vec<f32> = ruido(48_000, 9).iter().map(|x| x * 0.0005).collect();
    let salida = pasar(&[("tipo", 0.0), ("intervalo_1", -12.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)], &entrada);
    assert!(rms_db(&salida[9_600..]) < -60.0, "{}", rms_db(&salida[9_600..]));
}

#[test]
fn cambiar_tipo_no_da_golpe() {
    let fs = 48_000.0;
    let mut pedal = Octavador::default();
    listo(&mut pedal, fs, TIPICO);
    let original = seno(220.0, 0.5, 96_000, fs);
    let (mut izq, mut der) = (original.clone(), original.clone());
    for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
        if n == 400 {
            pedal.aplicar(&valores(&[("tipo", 1.0), ("intervalo_1", -12.0), ("nivel_1", 0.7), ("intervalo_2", 12.0), ("nivel_2", 0.3), ("directo", 1.0)]));
        }
        pedal.procesar(i, d);
    }
    assert!(salto_maximo(&izq[24_000..]) < 0.15, "salto de {}", salto_maximo(&izq[24_000..]));
}
```

- [ ] **Step 2:** `cargo test -p musa-plugin octavador` → FAIL. No compila: falta `Octavador`.
- [ ] **Step 3:** Implementar `Octavador` según Diseño y registrarlo en `mod.rs` y `Cadena::completa`.
- [ ] **Step 4:** `cargo test -p musa-plugin octavador` → 9 passed.
- [ ] **Step 5:** `cargo test -p musa-plugin --release cadena_completa_rendimiento -- --ignored --nocapture` → passed. Imprime < 1.5 s.

### Task 4: Documentación, instalación y prueba en vivo

**Files:**
- Modify: `README.md`: "nueve pedales" → "once pedales". Agregar Octavador y Flanger a la lista en su orden, con una línea cada uno.

- [ ] **Step 1:** `cargo test --workspace 2>&1 | grep -E "test result|FAILED"` → todo ok.
- [ ] **Step 2:** `cargo clippy --workspace 2>&1 | grep -c "^warning"`. No debe haber más avisos que antes (1).
- [ ] **Step 3:** `./instalar.sh` → termina sin error. El plugin queda en `~/.clap` y `~/.vst3`, y el binario `musa` reconstruido.
- [ ] **Step 4:** Abrir `musa` con `pw-jack` unos segundos y revisar `pw-link -l`: la entrada y salida siguen conectadas. Cerrar el proceso por su PID.
