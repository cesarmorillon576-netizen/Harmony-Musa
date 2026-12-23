# Harmony Musa

Pedalera multiefectos para guitarra eléctrica. Funciona como plugin de audio (CLAP/VST3) dentro de un DAW o como programa propio sin DAW, y viene acompañada del **Oráculo**, una aplicación nativa que diseña presets a partir de una descripción en lenguaje natural.

Escribes algo como *«quiero un sonido espacial, como flotar entre estrellas»* y el Oráculo elige los efectos y sus valores, le pone nombre al preset, le dibuja un icono y te avisa con voz cuando está listo. También puedes armar tus presets a mano en Musa, oyéndolos mientras tocas. Todo corre en tu computadora, sin servicios en la nube y sin tarjeta gráfica.

## Cómo funciona

```
Frase ──► Qwen (Ollama) ──► preset en JSON, validado contra un esquema
                                │
                                ├──► FastSD CPU dibuja el icono
                                ├──► se guarda en ~/.local/share/musa/presets
                                └──► Pocket TTS anuncia «Tu preset … está listo»

Plugin en el DAW ──► Recargar ──► eliges el preset ──► suena
```

- **La IA no procesa el audio.** El modelo de lenguaje solo decide qué pedales se encienden y con qué valores. El procesamiento de la señal está escrito en Rust dentro del plugin.
- **Un modelo en memoria a la vez.** Los tres modelos se ejecutan uno después del otro, y cada uno libera su memoria al terminar. Así el sistema cabe en una laptop modesta.
- **Tolerante a fallos.** Si falla el icono o la voz, el preset se guarda igual con un icono por defecto. Si el modelo de lenguaje no devuelve un preset válido, no se guarda nada.
- **Sin conexión.** Solo hace falta internet para descargar los modelos la primera vez.

## Los efectos

La cadena tiene once pedales en orden fijo, más una simulación de gabinete:

**Puerta → Octavador → Overdrive → Compresor → EQ → Gabinete → Chorus → Flanger → Phaser → Trémolo → Delay → Reverb**

| Pedal | Qué hace | Parámetros |
|---|---|---|
| Puerta de ruido | Silencia el zumbido cuando no tocas; aprende el piso de ruido y reduce el siseo de agudos | umbral, release, antisiseo |
| Octavador | Suma dos voces más graves o más agudas que la nota, con intervalo ajustable; Mono sigue una nota y sus octavas suenan sintetizadas, Poli aguanta acordes | tipo, voz 1, nivel 1, voz 2, nivel 2, directo |
| Overdrive | Saturación en seis tipos: Boost, Overdrive, Crunch, Distorsión, Fuzz y Metal | tipo, ganancia, tono, mezcla, graves, medios, nivel |
| Compresor | Empareja el volumen y sostiene las notas | umbral, ratio, ataque, release, ganancia |
| EQ | Ecualizador de tres bandas | graves, medios, agudos |
| Chorus | Duplica la señal con leves variaciones | velocidad, profundidad, mezcla |
| Flanger | Barrido metálico tipo jet | velocidad, profundidad, realimentación, mezcla |
| Phaser | Barrido que gira, sonido setentero | velocidad, profundidad, realimentación, mezcla |
| Trémolo | Sube y baja el volumen rítmicamente | velocidad, profundidad, forma |
| Delay | Repeticiones en cuatro tipos: Digital, Cinta (cada repetición más oscura y con vaivén), Reversa y Modulado | tipo, tiempo, repeticiones, mezcla, ping-pong |
| Reverb | Espacio en cinco tipos: Sala, Placa, Resorte, Shimmer (la cola sube una octava) y Modulada | tipo, tamaño, amortiguación, mezcla, brillo (solo Shimmer) |

El **afinador** es cromático y sirve para guitarra y bajo. Escucha la señal antes de los pedales y puede silenciar la salida mientras se afina.

Si el instrumento entra por un solo canal de la interfaz, Musa usa ese canal y descarta el otro.

El **gabinete** es un filtro que imita la respuesta de una bocina, para tocar directo a la interfaz sin amplificador. Hay bocina de guitarra y bocina de bajo, y cada preset guarda la suya. El botón de la cabecera cambia entre guitarra, bajo y apagado.

### Detalles del procesamiento

- **Overdrive:** sobremuestreo 2× y antiderivada de la saturación (ADAA) para reducir el aliasing.
- **Filtros:** biquads con las fórmulas del *Audio EQ Cookbook* de Robert Bristow-Johnson.
- **Reverb:** basada en Freeverb.
- **Volumen parejo:** cada preset se calibra al cargarse para que todos suenen a un nivel similar.
- **Tiempo real:** el hilo de audio no reserva memoria; las pruebas lo verifican con `assert_no_alloc`.

## En Musa

- **Medallones:** cada preset aparece con su icono; un clic lo activa.
- **Entrada:** ganancia de 0 a 40 dB antes de la cadena. Ajústala para que tus golpes fuertes lleguen a unos −18 dBFS, que es el nivel con que se calibran los presets.
- **auto / on / off:** por pedal, sigue al preset o lo fuerza encendido o apagado.
- **Edición manual:** un clic en un pedal abre sus controles. **Guardar** escribe los cambios en el preset y recalibra su volumen.
- **Recargar:** lee los presets nuevos que haya creado el Oráculo.
- **Nuevo:** crea un preset desde cero, llamado «Mi sonido», con todos los pedales apagados menos la puerta de ruido. Su nombre se cambia en el panel de edición y Musa le dibuja un icono al estilo de la cerámica griega a partir del nombre. Los iconos de los presets del Oráculo nunca se reemplazan.
- **Límite:** hasta 128 presets.

## Sin DAW

Con el comando `musa` (o **Musa** en el menú) la pedalera corre como programa propio a través de PipeWire, sin abrir un DAW.

- **Entrada y Salida:** dos selectores en la cabecera eligen la interfaz de la guitarra y por dónde sale el sonido. Cambiarlos reconecta al momento. La primera vez se usan la entrada y la salida predeterminadas del sistema.
- **Ajustes guardados:** la entrada, la salida, la ganancia, el gabinete y el último preset se guardan en `~/.config/musa/solo.json` y se restauran al abrir.
- **Bloque de audio:** el lanzador fija 256 muestras a 48 kHz con `pw-jack`, porque el modo sin DAW no admite que PipeWire cambie el tamaño de bloque mientras corre.

## Tecnologías

| Componente | Tecnología |
|---|---|
| Lenguaje | Rust |
| Plugin | [nih-plug](https://github.com/robbert-vdh/nih-plug) (CLAP y VST3) |
| Interfaces | [egui](https://github.com/emilk/egui) / eframe, en Musa y en el Oráculo |
| Modelo de lenguaje | [Ollama](https://ollama.com) con `qwen3.5:4b-q4_K_M` y salida estructurada por esquema JSON |
| Imagen | [FastSD CPU](https://github.com/rupeshs/fastsdcpu) con OpenVINO y el modelo `rupeshs/sdxs-512-0.9-openvino` (un solo paso) |
| Voz | [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) de Kyutai, en español |
| Audio del Oráculo | rodio |
| Musa sin DAW | modo standalone de nih-plug con JACK de PipeWire |

## Requisitos

- Linux. Se desarrolló en Linux Mint 22.3 con PipeWire.
- [Rust](https://rustup.rs) y las dependencias de sistema que pide nih-plug para compilar (ver su README).
- Un DAW compatible con CLAP o VST3. Se probó en Reaper; con PipeWire se lanza con `pw-jack reaper`.
- Para Musa sin DAW: PipeWire con `pw-jack` y `pw-link`.
- Para el Oráculo:
  - [Ollama](https://ollama.com) y el modelo: `ollama pull qwen3.5:4b-q4_K_M`
  - [FastSD CPU](https://github.com/rupeshs/fastsdcpu) instalado con su script
  - [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) en un entorno de Python: `pip install pocket-tts`

El plugin funciona por sí solo; las herramientas de IA solo hacen falta para crear presets nuevos.

## Instalación

```sh
./instalar.sh            # compila e instala el plugin y Musa sin DAW
./instalar.sh --oraculo  # también compila el Oráculo
./instalar.sh --tests    # corre las pruebas antes de instalar
./instalar.sh --limpio   # compila desde cero
```

El script:

1. Compila el plugin y lo instala en `~/.clap` y `~/.vst3`.
2. Compila Musa sin DAW y el Oráculo, y crea los comandos `musa` y `oraculo` en `~/.local/bin`, con sus entradas en el menú de aplicaciones.
3. Crea `~/.config/harmony-musa/config.toml` a partir de [`config.ejemplo.toml`](config.ejemplo.toml), si no existe.

Después, revisa en ese archivo las rutas de FastSD CPU y de Pocket TTS. Si falta alguna clave, se toma del ejemplo.

| Clave | Para qué |
|---|---|
| `modelo` | Modelo de Ollama |
| `fastsd_dir`, `fastsd_comando`, `fastsd_puerto` | Dónde está FastSD CPU y cómo arrancarlo |
| `fastsd_modelo` | Modelo de imagen |
| `[ia.tts] comando` | Comando de Pocket TTS |
| `idioma` | Idioma de la voz |

## Uso

1. Abre Musa con `musa`, o en el DAW vuelve a escanear los plugins y agrega **Harmony Musa** a una pista.
2. Para un preset con IA, abre el Oráculo con `oraculo`, describe el sonido que quieres y pulsa **Generar preset**. Cuando la voz anuncie el preset, pulsa **Recargar** en Musa y elige su medallón.
3. Para uno a mano, pulsa **Nuevo** en Musa, ponle nombre y ajusta los pedales mientras tocas. **Guardar** lo deja listo.

Cada preset se guarda en su propia carpeta dentro de `~/.local/share/musa/presets/`, con un `preset.json` y su `icono.png`.

## Compilar a mano

```sh
cargo xtask bundle musa-plugin --release   # plugin en target/bundled/
cargo build --release -p musa-plugin --features standalone --bin musa   # Musa sin DAW en target/release/musa
cargo build --release -p musa-app          # Oráculo en target/release/harmony-musa
cargo test --workspace                     # pruebas
```

El proyecto tiene 145 pruebas automatizadas. Las marcadas con `#[ignore]` necesitan los servicios de IA en marcha o miden rendimiento.

## Rendimiento

Medido en una laptop con AMD Ryzen 3 3250U (2 núcleos, 4 hilos), 9.6 GiB de RAM y sin GPU para IA:

| Etapa | Tiempo | Memoria |
|---|---|---|
| Qwen 3.5 4B, respuesta de ~100 tokens | ~72 s | ~4 GB |
| Icono con FastSD CPU (modelo ya descargado) | 12–14 s | ~2.6 GB |
| Voz con Pocket TTS | ~9.5 s | ~1 GB |
| Oráculo abierto, sin generar | — | ~53 MB |

Más detalles en [`docs/mediciones.md`](docs/mediciones.md).

## Estructura

```
musa-catalogo/   definición de los pedales, sus rangos y el formato de preset
musa-plugin/     Musa: procesamiento (src/dsp), interfaz, parámetros, presets y modo sin DAW (src/bin/musa.rs)
ia-flujo/        comunicación con Ollama, FastSD CPU y Pocket TTS
musa-app/        el Oráculo, aplicación nativa que genera los presets con IA
xtask/           empaquetado del plugin
scripts/         comandos musa y oraculo, icono y entradas del menú
docs/            mediciones y documentos de diseño
```
