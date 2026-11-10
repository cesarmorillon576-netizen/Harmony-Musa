# Harmony Musa

Pedalera multiefectos para guitarra eléctrica en forma de plugin de audio (CLAP/VST3), acompañada de una aplicación nativa que diseña presets a partir de una descripción en lenguaje natural.

Escribes algo como *«quiero un sonido espacial, como flotar entre estrellas»* y Musa elige los efectos y sus valores, le pone nombre al preset, le dibuja un icono y te avisa con voz cuando está listo. Todo corre en tu computadora, sin servicios en la nube y sin tarjeta gráfica.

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

La cadena tiene nueve pedales en orden fijo, más una simulación de gabinete:

**Puerta → Overdrive → Compresor → EQ → Gabinete → Chorus → Phaser → Trémolo → Delay → Reverb**

| Pedal | Qué hace | Parámetros |
|---|---|---|
| Puerta de ruido | Silencia el zumbido cuando no tocas; aprende el piso de ruido y reduce el siseo de agudos | umbral, release, antisiseo |
| Overdrive | Saturación en tres caracteres: boost, overdrive y distorsión | ganancia, tono, mezcla, modo |
| Compresor | Empareja el volumen y sostiene las notas | umbral, ratio, ataque, release, ganancia |
| EQ | Ecualizador de tres bandas | graves, medios, agudos |
| Chorus | Duplica la señal con leves variaciones | velocidad, profundidad, mezcla |
| Phaser | Barrido que gira, sonido setentero | velocidad, profundidad, realimentación, mezcla |
| Trémolo | Sube y baja el volumen rítmicamente | velocidad, profundidad, forma |
| Delay | Repeticiones, de un eco corto a paisajes largos | tiempo, realimentación, mezcla, ping-pong |
| Reverb | Espacio y ambiente | tamaño, amortiguación, mezcla |

El **gabinete** es un filtro que imita la respuesta de una bocina de guitarra, para tocar directo a la interfaz sin amplificador. Se activa o desactiva desde la cabecera del plugin.

### Detalles del procesamiento

- **Overdrive:** sobremuestreo 2× y antiderivada de la saturación (ADAA) para reducir el aliasing.
- **Filtros:** biquads con las fórmulas del *Audio EQ Cookbook* de Robert Bristow-Johnson.
- **Reverb:** basada en Freeverb.
- **Volumen parejo:** cada preset se calibra al cargarse para que todos suenen a un nivel similar.
- **Tiempo real:** el hilo de audio no reserva memoria; las pruebas lo verifican con `assert_no_alloc`.

## En el plugin

- **Medallones:** cada preset aparece con su icono; un clic lo activa.
- **Entrada:** ganancia de 0 a 40 dB antes de la cadena. Ajústala para que tus golpes fuertes lleguen a unos −18 dBFS, que es el nivel con que se calibran los presets.
- **auto / on / off:** por pedal, sigue al preset o lo fuerza encendido o apagado.
- **Edición manual:** un clic en un pedal abre sus controles. **Guardar** escribe los cambios en el preset y recalibra su volumen.
- **Recargar:** lee los presets nuevos que haya creado la app.

## Tecnologías

| Componente | Tecnología |
|---|---|
| Lenguaje | Rust |
| Plugin | [nih-plug](https://github.com/robbert-vdh/nih-plug) (CLAP y VST3) |
| Interfaces | [egui](https://github.com/emilk/egui) / eframe, en el plugin y en la app |
| Modelo de lenguaje | [Ollama](https://ollama.com) con `qwen3.5:4b-q4_K_M` y salida estructurada por esquema JSON |
| Imagen | [FastSD CPU](https://github.com/rupeshs/fastsdcpu) con OpenVINO y el modelo `rupeshs/sdxs-512-0.9-openvino` (un solo paso) |
| Voz | [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) de Kyutai, en español |
| Audio de la app | rodio |

## Requisitos

- Linux. Se desarrolló en Linux Mint 22.3 con PipeWire.
- [Rust](https://rustup.rs) y las dependencias de sistema que pide nih-plug para compilar (ver su README).
- Un DAW compatible con CLAP o VST3. Se probó en Reaper; con PipeWire se lanza con `pw-jack reaper`.
- Para la app:
  - [Ollama](https://ollama.com) y el modelo: `ollama pull qwen3.5:4b-q4_K_M`
  - [FastSD CPU](https://github.com/rupeshs/fastsdcpu) instalado con su script
  - [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) en un entorno de Python: `pip install pocket-tts`

El plugin funciona por sí solo; las herramientas de IA solo hacen falta para crear presets nuevos.

## Instalación

```sh
./instalar.sh            # compila e instala el plugin y la app
./instalar.sh --tests    # corre las pruebas antes de instalar
./instalar.sh --limpio   # compila desde cero
```

El script:

1. Compila el plugin y lo instala en `~/.clap` y `~/.vst3`.
2. Compila la app y crea el comando `musa` en `~/.local/bin`, con su entrada en el menú de aplicaciones.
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

1. En el DAW, vuelve a escanear los plugins y agrega **Harmony Musa** a una pista.
2. Abre la app con `musa`, describe el sonido que quieres y pulsa **Generar preset**.
3. Cuando la voz anuncie el preset, pulsa **Recargar** en el plugin y elige su medallón.

Cada preset se guarda en su propia carpeta dentro de `~/.local/share/musa/presets/`, con un `preset.json` y su `icono.png`.

## Compilar a mano

```sh
cargo xtask bundle musa-plugin --release   # plugin en target/bundled/
cargo build --release -p musa-app          # app en target/release/harmony-musa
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
| App de Musa abierta, sin generar | — | ~53 MB |

Más detalles en [`docs/mediciones.md`](docs/mediciones.md).

## Estructura

```
musa-catalogo/   definición de los pedales, sus rangos y el formato de preset
musa-plugin/     plugin: procesamiento (src/dsp), interfaz, parámetros y presets
ia-flujo/        comunicación con Ollama, FastSD CPU y Pocket TTS
musa-app/        aplicación nativa que genera los presets
xtask/           empaquetado del plugin
scripts/         comando musa, icono y entrada del menú
docs/            mediciones y documentos de diseño
```
