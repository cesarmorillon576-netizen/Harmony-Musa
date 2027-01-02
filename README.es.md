# Harmony Musa

[English](README.md)

Una pedalera para guitarra y bajo, hecha en Rust. Corre sola en Linux, Windows y Mac, o como plugin CLAP y VST3 en tu DAW.

![Musa](docs/musa.png)

Conectas la guitarra a la interfaz, abres Musa y tocas. Puedes armar tus sonidos a mano o pedírselos al **Oráculo**: escribes «surf con mucho eco» y te deja el preset listo para que lo ajustes.

La interfaz está en español y en inglés. Musa usa el idioma de tu sistema y puedes cambiarlo en el engrane.

## Qué trae

Doce pedales, siempre en este orden, con el gabinete después del EQ:

Puerta → Octavador → Overdrive → Compresor → EQ → Chorus → Flanger → Phaser → Trémolo → Doblador → Delay → Reverb

- **Overdrive:** Boost, Overdrive, Crunch, Distorsión, Fuzz y Metal.
- **Delay:** Digital, Cinta, Reversa y Modulado.
- **Reverb:** Sala, Placa, Resorte, Shimmer y Modulada.
- **Doblador:** una guitarra suena como dos, una a cada lado.
- **Octavador:** dos voces con el intervalo que quieras. Mono suena a sintetizador y sigue una nota a la vez. Poli transpone la guitarra misma, y con acordes completos todavía es experimental.
- **Gabinetes:** cinco de guitarra y tres de bajo, para tocar directo sin amplificador.
- **Afinador:** cromático, y puede silenciar la salida mientras afinas.

Trae siete presets para empezar: blues, funk, ambiental, metal y solista para guitarra, y dos para bajo. Musa empareja el volumen de los presets para que no pegue un brinco al cambiar de uno a otro.

## Instalar

Descarga tu versión desde [Releases](https://github.com/cmorillon/Harmony-Musa/releases) y descomprímela.

**[Tutorial de instalación paso a paso](https://github.com/cmorillon/Harmony-Musa/blob/master/docs/instalar.md)**, con los pasos para cada DAW y qué hacer si algo falla.

**Linux.** Trae el plugin y Musa sin DAW. Abre una terminal en la carpeta y corre `./instalar.sh`. Para usarla sin DAW hacen falta `pw-jack`, `pw-link` y `pactl`. Es donde la uso: Linux Mint 22.3 con PipeWire.

**Windows.** Trae el plugin y Musa sin DAW. No están firmados, así que antes de descomprimir haz clic derecho en el zip, entra a Propiedades, marca **Desbloquear** y acepta. Para tocar sin DAW abre `Harmony Musa.exe` y elige la entrada de tu guitarra en el engrane. Para el plugin copia `Harmony Musa.clap` a `C:\Program Files\Common Files\CLAP` y `Harmony Musa.vst3` a `C:\Program Files\Common Files\VST3`.

**Mac.** Trae el plugin y Musa sin DAW, para Intel y Apple Silicon. Como no están firmados por Apple, abre la Terminal, escribe `xattr -dr com.apple.quarantine ` con el espacio al final, arrastra ahí la carpeta descomprimida y dale Enter. Para tocar sin DAW abre `Harmony Musa.app`, acepta el permiso del micrófono, ciérrala, ábrela otra vez y elige la entrada de tu guitarra en el engrane. Para el plugin copia `Harmony Musa.clap` a `/Library/Audio/Plug-Ins/CLAP` y `Harmony Musa.vst3` a `/Library/Audio/Plug-Ins/VST3`.

El plugin de Windows lo probé con Reaper. La versión de Windows sin DAW es beta: todavía no la toco con una guitarra. La de Mac todavía no la pruebo en una computadora real. Si algo falla, abre un [issue](https://github.com/cmorillon/Harmony-Musa/issues).

### Reaper en Linux

Si usas Reaper con PipeWire, ábrelo con `pw-jack reaper` y vuelve a escanear los plugins. Pon la entrada de la pista en estéreo: Musa usa sola el lado por donde llega la guitarra.

## Cómo se usa

- Un clic en una franja del ánfora abre ese pedal. Otro clic lo prende o lo apaga.
- Las perillas se arrastran o se giran con la rueda. Con Mayús van más fino y con doble clic vuelven a su valor.
- El botón bajo el nombre del preset abre los gabinetes.
- El **+** crea un preset, a mano o con el Oráculo.
- En el engrane eliges la interfaz de audio y la IA.

Si suena débil, sube la **Entrada**. Lo ideal es que los golpes fuertes lleguen a unos −12 dBFS. La **Salida** solo cambia el volumen final.

Los presets se guardan cada uno en su carpeta, en `~/.local/share/musa/presets/`. En Windows es `%APPDATA%\musa\presets` y en Mac `~/Library/Application Support/musa/presets`.

## El Oráculo

Usa la IA que ya tengas en tu computadora: Ollama, LM Studio o llama.cpp. Si no tienes ninguna, puedes poner una API key de OpenRouter, OpenAI, Gemini, Groq u otro servicio compatible.

La IA no toca el audio, solo elige el estilo y qué tan cargado va. Los valores de los pedales salen de recetas que ya vienen en Musa, así que basta un modelo chico. Con LFM3 1.7B en una laptop con Ryzen 3 y sin GPU tarda unos 30 segundos.

Con API key, a ese servicio solo le llegan el texto que escribes, las instrucciones de Musa y tu clave. Tu audio nunca sale de tu computadora. La clave se queda en un archivo tuyo, `oraculo.json`.

Sin IA, todo lo demás funciona igual.

## Para meterle mano

Necesitas [Rust](https://rustup.rs) y las dependencias de [nih-plug](https://github.com/robbert-vdh/nih-plug). En Linux, `./instalar.sh` compila e instala todo, y con `--tests` corre las pruebas antes.

```sh
cargo test --workspace
cargo xtask bundle musa-plugin --release
cargo build --release -p musa-plugin --features standalone --bin musa
```

- `musa-catalogo/`: los pedales, sus rangos y el formato de los presets
- `musa-plugin/`: el audio (`src/dsp`), la interfaz (`src/gui`) y la versión sin DAW
- `ia-flujo/`: la conexión con las IA
- `docs/`: mediciones

La distorsión trabaja a 4× con ADAA para no meter notas falsas, los filtros salen del *Audio EQ Cookbook* de Robert Bristow-Johnson y la reverb parte de Freeverb. La interfaz está hecha con [egui](https://github.com/emilk/egui).

## Licencia

[GPL v3 o posterior](LICENSE). La letra Marcellus usa la SIL Open Font License, incluida en `musa-plugin/fuentes/OFL.txt`.
