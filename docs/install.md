# Installing Harmony Musa

[Español](instalar.md)

Download the file for your system from [Releases](https://github.com/cmorillon/Harmony-Musa/releases).

- [Mac](#mac)
- [Windows](#windows)
- [Linux](#linux)
- [Using Musa in your DAW](#using-musa-in-your-daw)
- [If something goes wrong](#if-something-goes-wrong)

Before you open Musa for the first time, turn down your monitors or headphones.

## Mac

It runs on Intel and Apple Silicon. I haven't played through it with a guitar on a real Mac yet.

### 1. Remove the block

Musa isn't signed by Apple, so macOS blocks it. Double-click the zip in Downloads to open it. Then open Terminal (Cmd + Space, type "Terminal"), paste this and press Enter:

```sh
xattr -dr com.apple.quarantine ~/Downloads/Harmony-Musa-Mac
```

If no message appears, it worked.

### 2. The app, without a DAW

1. Plug your guitar into **input 1 or 2** on your interface. The app doesn't use the others.
2. Open `Harmony Musa.app` and allow the microphone. That's how your guitar gets in.
3. Quit the app and open it again.
4. In the gear, choose your interface as input and output. Sound comes out of **outputs 1 and 2**.

### 3. The plugin

Paste this into Terminal. It asks for your Mac password, which stays hidden while you type:

```sh
cd ~/Downloads/Harmony-Musa-Mac
sudo mkdir -p /Library/Audio/Plug-Ins/VST3 /Library/Audio/Plug-Ins/CLAP
sudo cp -R "Harmony Musa.vst3" /Library/Audio/Plug-Ins/VST3/
sudo cp -R "Harmony Musa.clap" /Library/Audio/Plug-Ins/CLAP/
```

Next, go to [Using Musa in your DAW](#using-musa-in-your-daw).

## Windows

1. Before unzipping, right-click the zip, open **Properties**, check **Unblock** and accept.
2. Unzip the folder.
3. To play without a DAW, open `Harmony Musa.exe` and choose your interface in the gear. Plug your guitar into input 1 or 2. This version is a beta.
4. For the plugin, copy `Harmony Musa.vst3` to `C:\Program Files\Common Files\VST3` and `Harmony Musa.clap` to `C:\Program Files\Common Files\CLAP`. Then rescan the plugins in your DAW.

## Linux

Open a terminal in the folder where you downloaded the file:

```sh
tar -xzf Harmony-Musa-Linux.tar.gz
cd Harmony-Musa-Linux
./instalar.sh
```

It installs the plugin in `~/.clap` and `~/.vst3`, and adds Musa to your applications menu. The standalone version needs `pw-jack`, `pw-link` and `pactl`.

## Using Musa in your DAW

It's the same in almost all of them:

1. Rescan your plugins.
2. In the audio settings, choose your interface and a buffer of 128.
3. Create an audio track and choose your guitar's input. If you set it to stereo, Musa picks the side your guitar comes in on.
4. Turn on the track's monitoring.
5. Add Harmony Musa as an effect on that track.

In most of them, recording this way saves the clean guitar, so you can change presets later.

| DAW | Format | Where to scan | How to hear yourself |
|---|---|---|---|
| Ableton Live 10.1 or newer | VST3 | **Settings → Plug-Ins**, turn on the VST3 system folders and press **Rescan** | **Audio From** on **Ext. In** and **Monitor** on **In**. If your channel isn't listed, turn it on in **Settings → Audio → Input Config** |
| Bitwig Studio | CLAP or VST3 | **Settings → Locations** | Choose the input on the track and turn on its monitoring |
| Cubase | VST3 | **Studio → VST Plug-in Manager** | Turn on the speaker button on the track and put Musa in **Inserts** |
| FL Studio | VST3 or CLAP | **Options → Manage plugins → Find installed plugins** | In the **Mixer**, choose the track's input and put Musa in an effect slot. On Windows you need an ASIO driver |
| Reaper | CLAP or VST3 | **Options → Preferences → Plug-ins** | Arm the track, turn on its monitoring and add Musa in **FX** |
| Studio One | VST3 | When the program starts | Turn on the track's monitoring and put Musa in **Inserts** |

Of these, I've only tested Reaper, on Linux and Windows. Menu names may change between versions.

On Linux with PipeWire, open Reaper with `pw-jack reaper`.

Logic, GarageBand and Pro Tools don't load VST3 or CLAP plugins. With those, play through the standalone version.

## If something goes wrong

**macOS says it's damaged or can't be opened.** Repeat step 1. If the folder isn't in Downloads, type `xattr -dr com.apple.quarantine ` with the space at the end, drag the folder into Terminal and press Enter.

**The plugin doesn't show up on Mac.** Paste this and rescan:

```sh
sudo xattr -dr com.apple.quarantine "/Library/Audio/Plug-Ins/VST3/Harmony Musa.vst3" "/Library/Audio/Plug-Ins/CLAP/Harmony Musa.clap"
```

**The app opens but there's no sound.** Check that your guitar is in input 1 or 2 and your monitors use outputs 1 and 2. On Mac, go to **System Settings → Privacy & Security → Microphone**, turn on Harmony Musa and open it again. On Windows, check the microphone permission in **Settings → Privacy**.

**I hear the clean guitar on top.** Turn off direct monitoring on your interface.

**There's a delay when I play.** In your DAW, lower the buffer to 128 or 64. In the Mac app the buffer is fixed.

**It sounds muffled.** Musa already includes a cabinet. Turn off any other amp or cabinet simulator in the path.

If it still doesn't work, open an [issue](https://github.com/cmorillon/Harmony-Musa/issues) with your system, your DAW and what happened.
