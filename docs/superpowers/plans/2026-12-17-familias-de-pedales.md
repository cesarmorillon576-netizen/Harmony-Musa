# Familias de pedales — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tipos dentro de la Distorsión (6), el Delay (4) y la Reverb (5), elegidos con un menú de Tipo, más Graves, Medios y Nivel en la distorsión.

**Architecture:**
- **Catálogo:**
  - Cada `ParamSpec` declara a qué tipos aplica.
  - Las etiquetas de opciones se buscan por pedal y clave.
  - Una función `preparar_preset` migra los presets y los valida.
- **DSP:** cada pedal contiene sus motores por tipo y un fundido de unos 30 ms al cambiar de tipo.
- **Granos:** el desplazador del octavador se extrae a `dsp/granos.rs` para que el shimmer lo reuse.

**Tech Stack:** Rust, nih-plug, egui. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-17-familias-de-pedales-design.md`

## Global Constraints

- **Reglas de trabajo:**
  - César hace los commits. No hacer commit ni push.
  - Código sin comentarios. Texto de interfaz en español y sin punto y coma.
  - Sin dependencias nuevas. Sin asignaciones en `procesar`.
- **Claves y rangos de los pedales:**
  - Distorsión: `modo` 0..5 def 1 (Boost, Overdrive, Crunch, Distorsión, Fuzz, Metal), `graves_db` -12..12 def 0, `medios_db` -12..12 def 0, `nivel_db` -12..12 def 0.
  - Delay: `tipo` 0..3 def 0 (Digital, Cinta, Reversa, Modulado). Tiempo, realimentación, mezcla y ping-pong como hoy. El nombre visible de `realimentacion` pasa a "Repeticiones".
  - Reverb: `tipo` 0..4 def 0 (Sala, Placa, Resorte, Shimmer, Modulada), `brillo` 0..1 def 0.5 y solo aplica a Shimmer.
- **Compatibilidad de presets:**
  - `VERSION_PRESET = 2`.
  - Un preset con versión < 2 y `overdrive.modo == 2` pasa a `modo = 5`, y su versión sube a 2.
  - Con perillas nuevas en 0 y tipos por defecto, la salida es idéntica a la de hoy.
- **Rendimiento:** `cadena_completa_rendimiento` < 1.5 s, también con Delay Cinta y Reverb Shimmer.

## Review Focus

1. **Preset v1 con Metal que luego se edita a Crunch y se guarda.** Al recargar debe seguir en Crunch. Prueba `migrar_no_toca_presets_nuevos` (tarea 1).
2. **Cambiar de tipo de delay o reverb con la cola sonando.** No debe dar golpe. Prueba `cambiar_tipo_no_da_golpe` en delay y reverb (tareas 3 y 4).
3. **Shimmer con tamaño 1 y brillo 1 durante varios segundos.** No debe dispararse: la octava realimentada se mantiene acotada. Prueba `shimmer_acotado` (tarea 4).
4. **Delay Reversa con `tiempo_ms` cambiando mientras suena.** No debe haber saltos fuertes ni lecturas fuera de la línea. Prueba `reversa_con_tiempo_moviendose` (tarea 3).
5. **Tipos nuevos con perillas por defecto.** El volumen debe quedar parecido al de sus vecinos, dentro de ±6 dB del tipo por defecto. Prueba `tipos_con_volumen_parecido` en cada pedal.

---

### Task 1: Infraestructura de tipos (catálogo, migración, GUI)

**Files:** `musa-catalogo/src/lib.rs`, `musa-catalogo/tests/catalogo.rs`, `musa-plugin/src/ajustes.rs`, `musa-plugin/src/gui.rs`, `musa-plugin/src/lib.rs`, `musa-app/src/*` (llamadas a `opciones` y carga).

**Interfaces (Produces):**
- `ParamSpec.tipos: &'static [u8]`. Vacío significa que aplica a todos.
- `pub fn aplica(spec: &ParamSpec, tipo: f32) -> bool`
- `pub fn tipo_actual(id: PedalId, valores: &BTreeMap<String, f32>) -> f32`. Lee `modo` o `tipo` según el pedal, y da 0 si el pedal no tiene.
- `pub fn opciones(id: PedalId, clave: &str) -> &'static [&'static str]`
- `formatear_valor(id, spec, valor)`
- `pub fn preparar_preset(preset: &mut Preset)`. Migra y luego valida.
- `listar_presets` llama a `preparar_preset`.
- **En el plugin:**
  - `lib.rs` usa `preparar_preset` sobre los fusionados.
  - La GUI usa un menú desplegable (`egui::ComboBox`) cuando hay más de 3 opciones.
  - El panel omite los params que no aplican al tipo actual.

**Pasos:**
- [ ] Agregar las pruebas en `catalogo.rs`:
  - `migrar_metal_viejo` (v1 con modo 2 → modo 5 y versión 2);
  - `migrar_no_toca_presets_nuevos` (v2 con modo 2 → sigue 2);
  - `opciones_por_pedal` (`opciones(Octavador, "tipo")` es Mono/Poli y `opciones(Delay, "tipo")` tiene 4);
  - `brillo_solo_en_shimmer`.
- [ ] Verlas fallar: `cargo test -p musa-catalogo`.
- [ ] Implementar. Ampliar ya los rangos y etiquetas de `modo` (0..5), Delay `tipo` (0..3) y Reverb `tipo` y `brillo`. Los motores siguen tratando tipos desconocidos como el tipo por defecto, así que nada suena distinto todavía.
- [ ] Ajustar `todo_discreto_tiene_una_etiqueta_por_valor` a `opciones(pedal.id, clave)`.
- [ ] Ajustar las llamadas en la GUI y en el Oráculo.
- [ ] Panel de la GUI: un param se pinta solo si `aplica(spec, tipo_actual)`. El ancho se reparte entre los visibles.
- [ ] Correr `cargo test --workspace` y confirmar que todo pasa.

### Task 2: Tipos de distorsión y perillas nuevas

**Files:** `musa-plugin/src/dsp/overdrive.rs`, `musa-app/src/prompt.rs`.

**Pasos:**
- [ ] Agregar las pruebas en `overdrive.rs`:
  - `cada_tipo_satura_distinto`: para los 6 tipos con seno de 220 Hz, cada uno modifica la señal y los espectros de cada par de tipos difieren.
  - `perillas_en_cero_no_cambian_el_sonido`: para modo 0, 1 y 5, con `graves_db`, `medios_db` y `nivel_db` en 0, la salida es igual muestra a muestra a la de antes. Hay que capturar una referencia antes del cambio con una suma o hash de la salida.
  - `metal_suena_como_el_modo_2_viejo`.
  - `nivel_sube_y_baja`: +6 dB da unos 2× de RMS.
  - `graves_y_medios_mueven_su_banda`.
  - `fuzz_satura_mas_que_distorsion`.
  - `tipos_con_volumen_parecido`.
- [ ] Verlas fallar.
- [ ] Implementar:
  - `Caracter`: el mapeo 0..5 conserva Boost (0), Overdrive (1) y Metal (5), que es el `Distorsion` actual.
  - Crunch, Distorsión y Fuzz: nuevos según el spec.
  - EQ posterior: estante bajo de 120 Hz y campana de 800 Hz con Q 0.8.
  - Nivel en dB al final.
- [ ] Prompt del Oráculo:
  - "overdrive modo 2" pasa a "modo 5";
  - se agregan las guías "crunch: modo 2 ganancia 15-25" y "fuzz: modo 4 ganancia 30-40".
- [ ] Correr `cargo test --workspace` y confirmar que todo pasa.

### Task 3: Tipos de delay

**Files:** `musa-plugin/src/dsp/delay.rs`.

**Pasos:**
- [ ] Agregar las pruebas:
  - `digital_igual_que_antes`: es una referencia capturada antes del cambio.
  - `cinta_oscurece_cada_repeticion`: con un impulso, la segunda repetición tiene menos energía arriba de 3 kHz que la primera.
  - `reversa_suena_al_reves`: un golpe con caída rápida sale como subida lenta, porque la energía del segmento crece con el tiempo.
  - `modulado_varia_el_tiempo`.
  - `cambiar_tipo_no_da_golpe`.
  - `reversa_con_tiempo_moviendose`.
  - En cada tipo: estable con ruido y sin asignaciones.
  - `tipos_con_volumen_parecido`.
- [ ] Verlas fallar.
- [ ] Implementar los motores dentro de `Delay`, con un `tipo` actual y otro previo, más una rampa de fundido de 30 ms.
- [ ] Correr `cargo test --workspace` y confirmar que todo pasa.

### Task 4: Tipos de reverb (con granos compartidos)

**Files:**
- Create: `musa-plugin/src/dsp/granos.rs`, con el desplazador del octavador movido sin cambios de sonido. Las pruebas del octavador deben seguir pasando.
- Modify: `musa-plugin/src/dsp/octavador.rs`, `musa-plugin/src/dsp/reverb.rs`.

**Pasos:**
- [ ] Extraer `granos.rs` y correr `cargo test -p musa-plugin octavador`, que debe seguir en verde.
- [ ] Agregar las pruebas:
  - `sala_igual_que_antes`: referencia capturada.
  - `placa_mas_brillante_que_sala`.
  - `resorte_dispersa`: el impulso sale con chirp, es decir que los agudos llegan antes que los graves o al revés, medido con energía por banda en ventanas.
  - `shimmer_sube_la_octava`: con seno de 220 Hz, la cola tiene energía en la banda de 440 Hz.
  - `shimmer_acotado`.
  - `modulada_no_es_estatica`.
  - `cambiar_tipo_no_da_golpe`.
  - En cada tipo: estable y sin asignaciones.
  - `tipos_con_volumen_parecido`.
- [ ] Verlas fallar.
- [ ] Implementar los motores y el fundido.
- [ ] Correr `cargo test --workspace` y confirmar que todo pasa.

### Task 5: Cierre

- [ ] `cadena_completa_rendimiento`: agregar una variante con Delay Cinta y Reverb Shimmer. Ambas deben quedar en menos de 1.5 s, corriendo `--release --ignored`.
- [ ] README: tabla de pedales con los tipos.
- [ ] `cargo clippy --workspace`: sin avisos nuevos.
- [ ] `./instalar.sh` debe salir con código 0.
