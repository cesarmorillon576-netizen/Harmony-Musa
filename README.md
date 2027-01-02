# Harmony Musa

[Español](README.es.md)

A multi-effects pedalboard for guitar and bass, written in Rust. It runs on its own on Linux, Windows and Mac, or as a CLAP and VST3 plugin in your DAW.

![Musa](docs/musa.png)

Plug your guitar into your interface, open Musa and play. You can build your sounds by hand or ask the **Oráculo** (oracle) for one: type "surf con mucho eco" (surf with lots of echo) and it leaves you a preset ready to tweak.

The interface is in English and Spanish. Musa follows your system language, and you can switch it in the gear.

## What's inside

Twelve pedals, always in this order, with the cabinet after the EQ:

Gate → Octaver → Overdrive → Compressor → EQ → Chorus → Flanger → Phaser → Tremolo → Doubler → Delay → Reverb

- **Overdrive:** Boost, Overdrive, Crunch, Distortion, Fuzz and Metal.
- **Delay:** Digital, Tape, Reverse and Modulated.
- **Reverb:** Room, Plate, Spring, Shimmer and Modulated.
- **Doubler:** one guitar sounds like two, one on each side.
- **Octaver:** two voices at any interval you like. Mono sounds like a synth and follows one note at a time. Poly shifts the guitar itself, and with full chords it's still experimental.
- **Cabinets:** five for guitar and three for bass, so you can play without an amp.
- **Tuner:** chromatic, and it can mute the output while you tune.

It comes with seven presets to get you started: blues, funk, ambient, metal and lead for guitar, and two for bass. Musa evens out the volume between presets so it doesn't jump when you switch.

## Install

Download your version from [Releases](https://github.com/cmorillon/Harmony-Musa/releases) and unzip it.

**[Step-by-step install guide](https://github.com/cmorillon/Harmony-Musa/blob/master/docs/install.md)**, with steps for each DAW and what to do if something goes wrong.

**Linux.** Includes the plugin and the standalone version. Open a terminal in the folder and run `./instalar.sh`. The standalone version needs `pw-jack`, `pw-link` and `pactl`. This is where I use it: Linux Mint 22.3 with PipeWire.

**Windows.** Includes the plugin and the standalone version. They aren't signed, so before unzipping, right-click the zip, open Properties, check **Unblock** and accept. To play without a DAW, open `Harmony Musa.exe` and choose your guitar input in the gear. For the plugin, copy `Harmony Musa.clap` to `C:\Program Files\Common Files\CLAP` and `Harmony Musa.vst3` to `C:\Program Files\Common Files\VST3`.

**Mac.** Includes the plugin and the standalone version, for Intel and Apple Silicon. They aren't signed by Apple, so open Terminal, type `xattr -dr com.apple.quarantine ` with the space at the end, drag the unzipped folder in and press Enter. To play without a DAW, open `Harmony Musa.app`, allow the microphone, quit, open it again and choose your guitar input in the gear. For the plugin, copy `Harmony Musa.clap` to `/Library/Audio/Plug-Ins/CLAP` and `Harmony Musa.vst3` to `/Library/Audio/Plug-Ins/VST3`.

I tested the Windows plugin with Reaper. The standalone Windows version is a beta: I haven't played through it with a guitar yet. I also haven't tried the Mac one on a real computer yet. If something breaks, open an [issue](https://github.com/cmorillon/Harmony-Musa/issues), in English or Spanish.

### Reaper on Linux

If you use Reaper with PipeWire, open it with `pw-jack reaper` and rescan your plugins. Set the track input to stereo: Musa picks the side your guitar comes in on.

## How to use it

- Click a band on the amphora to open that pedal. Click again to turn it on or off.
- Drag the knobs or use the mouse wheel. Hold Shift for finer steps, double-click to reset.
- The button under the preset name opens the cabinets.
- The **+** creates a preset, by hand or with the Oráculo.
- The gear is where you choose the AI and, in the standalone version, your audio interface.

If it sounds weak, turn up **Input**. Your hardest hits should land around −12 dBFS. **Output** only changes the final volume.

Each preset is saved in its own folder, in `~/.local/share/musa/presets/`. On Windows it's `%APPDATA%\musa\presets` and on Mac `~/Library/Application Support/musa/presets`.

## The Oráculo

It uses the AI you already have on your computer: Ollama, LM Studio or llama.cpp. If you don't have one, you can use an API key from OpenRouter, OpenAI, Gemini, Groq or any compatible service.

The AI never touches the audio. It only picks the style and how far to push it. The pedal settings come from recipes built into Musa, so a small model is enough. With LFM3 1.7B on a Ryzen 3 laptop with no GPU, it takes about 30 seconds.

With an API key, the service only gets the text you type, Musa's instructions and your key. Your audio never leaves your computer. The key stays in a file of yours, `oraculo.json`.

Without AI, everything else works the same.

## Building it

You need [Rust](https://rustup.rs) and the [nih-plug](https://github.com/robbert-vdh/nih-plug) dependencies. On Linux, `./instalar.sh` builds and installs everything, and `--tests` runs the tests first.

```sh
cargo test --workspace
cargo xtask bundle musa-plugin --release
cargo build --release -p musa-plugin --features standalone --bin musa
```

- `musa-catalogo/`: the pedals, their ranges and the preset format
- `musa-plugin/`: the audio (`src/dsp`), the interface (`src/gui`) and the standalone version
- `ia-flujo/`: the connection to the AI services
- `docs/`: measurements

The distortion runs at 4× with ADAA to keep aliasing down, the filters come from Robert Bristow-Johnson's *Audio EQ Cookbook* and the reverb starts from Freeverb. The interface is built with [egui](https://github.com/emilk/egui).

## License

[GPL v3 or later](LICENSE). The Marcellus typeface uses the SIL Open Font License, included in `musa-plugin/fuentes/OFL.txt`.
