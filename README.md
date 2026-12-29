# Harmony Musa

Pedalera multiefectos para guitarra y bajo. Funciona como plugin de audio (CLAP/VST3) dentro de un DAW o como programa propio sin DAW, e incluye el **Oráculo**, que arma un preset a partir de una descripción en lenguaje natural.

Escribes algo como *«surf con mucho eco»* y el Oráculo elige los efectos, ajusta sus valores y le pone nombre. También puedes armar tus presets a mano, oyéndolos mientras tocas. El Oráculo usa la IA que tengas en tu computadora. Si no hay ninguna, acepta una API key.

## Cómo funciona

```
Frase ──► modelo de lenguaje ──► receta corta: estilo, distorsión, espacio, brillo, nombre
                                      │
                                      └──► Musa la convierte en valores de pedal, nivela el volumen y guarda el preset
```

- **La IA no procesa el audio.** Solo elige el estilo y cuánto moverlo. Los valores de cada pedal salen de recetas escritas en Musa, así que un modelo pequeño basta.
- **Detección automática.** Busca Ollama, LM Studio (puerto 1234) y llama.cpp (puerto 8080). Si Ollama está apagado, lo enciende para responder y lo apaga al terminar.
- **API key opcional.** OpenRouter, OpenAI, Gemini, Groq u otro servicio compatible. Solo se envía el texto del pedido, y solo a ese servicio. La clave se guarda en `~/.config/musa/oraculo.json`, legible únicamente por tu usuario.
- **Sin IA todo lo demás funciona igual.**

## Los efectos

La cadena tiene once pedales en orden fijo, más una simulación de gabinete:

**Puerta → Octavador → Overdrive → Compresor → EQ → Gabinete → Chorus → Flanger → Phaser → Trémolo → Delay → Reverb**

| Pedal | Qué hace | Parámetros |
|---|---|---|
| Puerta de ruido | Silencia el zumbido cuando no tocas; aprende el piso de ruido y reduce el siseo de agudos | umbral, release, antisiseo |
| Octavador | Suma dos voces más graves o más agudas que la nota, con intervalo ajustable; Mono sigue una nota y suena a sintetizador, Poli aguanta acordes | tipo, voz 1, nivel 1, voz 2, nivel 2, directo |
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

El **gabinete** es un filtro que imita la respuesta de una bocina, para tocar directo a la interfaz sin amplificador. Hay cinco de guitarra (Clásico, Abierto, Brillante, Rockero y Moderno) y tres de bajo (Bajo clásico, Con pegada y Redondo), y cada preset guarda el suyo. El botón de la cabecera abre una ventana con todos y la opción de apagarlo.

### Detalles del procesamiento

- **Overdrive:** sobremuestreo 2× y antiderivada de la saturación (ADAA) para reducir el aliasing.
- **Filtros:** biquads con las fórmulas del *Audio EQ Cookbook* de Robert Bristow-Johnson.
- **Reverb:** basada en Freeverb.
- **Volumen parejo:** cada preset se calibra al cargarse para que todos suenen a un nivel similar.
- **Tiempo real:** el hilo de audio no reserva memoria; las pruebas lo verifican con `assert_no_alloc`.

## En Musa

![Musa](docs/musa.png)

- **Lista:** cada preset con su icono. Un punto marca los que tienen cambios sin guardar.
- **Ánfora:** la señal baja de la boca al pie por los once pedales. Un clic elige un pedal y otro lo prende o lo apaga. Las figuras se mueven con lo que cada pedal hace de verdad: la puerta se abre, el compresor aprieta, el delay salta con cada eco.
- **Teatro:** las gradas miden el volumen de entrada y cada golpe de púa las recorre.
- **Perillas:** se arrastran, giran con la rueda y vuelven a su valor con doble clic. Con Mayús el ajuste es fino.
- **Entrada:** de 0 a 40 dB antes de la cadena. Los golpes fuertes deben llegar a unos −12 dBFS, que es el nivel con que se calibran los presets.
- **Salida:** volumen final, de silencio a +6 dB. No cambia el tono ni los presets. Doble clic la regresa a 0 dB.
- **Guardar** aparece cuando el preset vigente tiene cambios. El nombre se cambia con un clic sobre él.
- **Nuevo (+)** ofrece dos caminos: armar el preset a mano, con todo apagado menos la puerta de ruido, o pedírselo al Oráculo. En ambos casos Musa le dibuja un icono de cerámica griega. **Recargar** lee los presets del disco.
- **Configuración (engrane):** elige la IA del Oráculo y la prueba. Sin DAW también elige los aparatos de audio.
- **Tamaño:** la ventana se adapta desde 840 × 600. En un DAW se jala de la esquina.
- **Límite:** hasta 128 presets.

## Sin DAW

Con el comando `musa` (o **Musa** en el menú) la pedalera corre como programa propio a través de PipeWire, sin abrir un DAW.

- **Audio:** el engrane de la barra elige la interfaz de la guitarra y por dónde sale el sonido. Cambiarlos reconecta al momento. La primera vez se usan la entrada y la salida predeterminadas del sistema.
- **Ajustes guardados:** los aparatos, los volúmenes de entrada y salida y el último preset se guardan en `~/.config/musa/solo.json` y se restauran al abrir.
- **Bloque de audio:** el lanzador fija 256 muestras a 48 kHz con `pw-jack`, porque el modo sin DAW no admite que PipeWire cambie el tamaño de bloque mientras corre.

## Tecnologías

| Componente | Tecnología |
|---|---|
| Lenguaje | Rust |
| Plugin | [nih-plug](https://github.com/robbert-vdh/nih-plug) (CLAP y VST3) |
| Interfaces | [egui](https://github.com/emilk/egui) |
| Modelo de lenguaje | [Ollama](https://ollama.com), LM Studio, llama.cpp o un servicio compatible con OpenAI, con salida estructurada por esquema JSON |
| Musa sin DAW | modo standalone de nih-plug con JACK de PipeWire |

## Requisitos

- Linux. Se desarrolló en Linux Mint 22.3 con PipeWire.
- [Rust](https://rustup.rs) y las dependencias de sistema que pide nih-plug para compilar (ver su README).
- Un DAW compatible con CLAP o VST3. Se probó en Reaper; con PipeWire se lanza con `pw-jack reaper`.
- Para Musa sin DAW: PipeWire con `pw-jack` y `pw-link`.
- Para el Oráculo de Musa: Ollama, LM Studio o llama.cpp con cualquier modelo, o una API key.

El plugin funciona por sí solo; las herramientas de IA solo hacen falta para crear presets nuevos.

## Instalación

```sh
./instalar.sh            # compila e instala el plugin y Musa sin DAW
./instalar.sh --tests    # corre las pruebas antes de instalar
./instalar.sh --limpio   # compila desde cero
```

El script:

1. Compila el plugin y lo instala en `~/.clap` y `~/.vst3`.
2. Compila Musa sin DAW y crea el comando `musa` en `~/.local/bin`, con su entrada en el menú de aplicaciones.

## Uso

1. Abre Musa con `musa`, o en el DAW vuelve a escanear los plugins y agrega **Harmony Musa** a una pista.
2. Para un preset con IA, pulsa **+**, describe el sonido y pulsa **Pedir**. Aparece elegido en la lista al terminar.
3. Para uno a mano, pulsa **+** y **Armarlo a mano**, ponle nombre y ajusta los pedales mientras tocas. **Guardar** lo deja listo.

Cada preset se guarda en su propia carpeta dentro de `~/.local/share/musa/presets/`, con un `preset.json` y su `icono.png`.

## Compilar a mano

```sh
cargo xtask bundle musa-plugin --release   # plugin en target/bundled/
cargo build --release -p musa-plugin --features standalone --bin musa   # Musa sin DAW en target/release/musa
cargo test --workspace                     # pruebas
```

El proyecto tiene 264 pruebas automatizadas. Las marcadas con `#[ignore]` necesitan los servicios de IA en marcha o miden rendimiento.

## Rendimiento

Medido en una laptop con AMD Ryzen 3 3250U (2 núcleos, 4 hilos), 9.6 GiB de RAM y sin GPU para IA:

| Etapa | Tiempo | Memoria |
|---|---|---|
| Oráculo en Musa con LFM3 1.7B | 22–35 s | ~1.1 GB |

Más detalles en [`docs/mediciones.md`](docs/mediciones.md).

## Estructura

```
musa-catalogo/   definición de los pedales, sus rangos y el formato de preset
musa-plugin/     Musa: procesamiento (src/dsp), interfaz, parámetros, presets y modo sin DAW (src/bin/musa.rs)
ia-flujo/        detección y comunicación con las IA locales o por API key
xtask/           empaquetado del plugin
scripts/         comando musa, icono y entrada del menú
docs/            mediciones y documentos de diseño
```

## Licencia

GNU General Public License v3.0 o posterior. El texto completo está en [LICENSE](LICENSE). La letra Marcellus se distribuye con la SIL Open Font License, incluida en `musa-plugin/fuentes/OFL.txt`.
