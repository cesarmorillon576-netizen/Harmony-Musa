# Instalar Harmony Musa

[English](install.md)

Descarga el archivo de tu sistema desde [Releases](https://github.com/cmorillon/Harmony-Musa/releases).

- [Mac](#mac)
- [Windows](#windows)
- [Linux](#linux)
- [Usar Musa en tu DAW](#usar-musa-en-tu-daw)
- [Si algo falla](#si-algo-falla)

Antes de abrir Musa por primera vez, baja el volumen de tus monitores o audífonos.

## Mac

Funciona en Intel y Apple Silicon. Todavía no la pruebo con guitarra en una Mac real.

### 1. Quitar el bloqueo

Musa no está firmada por Apple, así que macOS la bloquea. Abre el zip con doble clic en Descargas. Luego abre la Terminal (Cmd + Espacio, escribe «Terminal»), pega esto y dale Enter:

```sh
xattr -dr com.apple.quarantine ~/Downloads/Harmony-Musa-Mac
```

Si no aparece ningún mensaje, quedó bien.

### 2. La app, sin DAW

1. Conecta la guitarra a la **entrada 1 o 2** de tu interfaz. La app no usa las demás.
2. Abre `Harmony Musa.app` y acepta el permiso del micrófono. Por ahí entra la guitarra.
3. Cierra la app y ábrela otra vez.
4. En el engrane elige tu interfaz como entrada y como salida. El sonido sale por las **salidas 1 y 2**.

### 3. El plugin

Pega esto en la Terminal. Te va a pedir la contraseña de la Mac, que no se ve mientras la escribes:

```sh
cd ~/Downloads/Harmony-Musa-Mac
sudo mkdir -p /Library/Audio/Plug-Ins/VST3 /Library/Audio/Plug-Ins/CLAP
sudo cp -R "Harmony Musa.vst3" /Library/Audio/Plug-Ins/VST3/
sudo cp -R "Harmony Musa.clap" /Library/Audio/Plug-Ins/CLAP/
```

Ahora sigue con [Usar Musa en tu DAW](#usar-musa-en-tu-daw).

## Windows

1. Antes de descomprimir, haz clic derecho en el zip, entra a **Propiedades**, marca **Desbloquear** y acepta.
2. Descomprime la carpeta.
3. Para tocar sin DAW, abre `Harmony Musa.exe` y elige tu interfaz en el engrane. Conecta la guitarra a la entrada 1 o 2. Esta versión es beta.
4. Para el plugin, copia `Harmony Musa.vst3` a `C:\Program Files\Common Files\VST3` y `Harmony Musa.clap` a `C:\Program Files\Common Files\CLAP`. Después vuelve a escanear los plugins en tu DAW.

## Linux

Abre una terminal en la carpeta donde descargaste el archivo:

```sh
tar -xzf Harmony-Musa-Linux.tar.gz
cd Harmony-Musa-Linux
./instalar.sh
```

Instala el plugin en `~/.clap` y `~/.vst3`, y deja Musa en el menú de aplicaciones. Para usarla sin DAW hacen falta `pw-jack`, `pw-link` y `pactl`.

## Usar Musa en tu DAW

En casi todos es igual:

1. Vuelve a escanear los plugins.
2. En los ajustes de audio elige tu interfaz y un buffer de 128.
3. Crea una pista de audio y elige la entrada de tu guitarra. Si la pones en estéreo, Musa usa sola el lado por donde llega.
4. Prende el monitoreo de la pista.
5. Agrega Harmony Musa como efecto en esa pista.

En la mayoría, si grabas así se guarda la guitarra limpia y puedes cambiar de preset después.

| DAW | Formato | Dónde escanear | Cómo escucharte |
|---|---|---|---|
| Ableton Live 10.1 o más nuevo | VST3 | **Settings → Plug-Ins**, prende las carpetas de sistema de VST3 y dale **Rescan** | **Audio From** en **Ext. In** y **Monitor** en **In**. Si no sale tu canal, préndelo en **Settings → Audio → Input Config** |
| Bitwig Studio | CLAP o VST3 | **Settings → Locations** | Elige la entrada en la pista y prende su monitoreo |
| Cubase | VST3 | **Studio → VST Plug-in Manager** | Prende el botón de la bocina en la pista y pon Musa en **Inserts** |
| FL Studio | VST3 o CLAP | **Options → Manage plugins → Find installed plugins** | En el **Mixer**, elige la entrada de la pista y pon Musa en un espacio de efectos. En Windows necesitas un driver ASIO |
| Reaper | CLAP o VST3 | **Options → Preferences → Plug-ins** | Arma la pista, prende su monitoreo y agrega Musa en **FX** |
| Studio One | VST3 | Al abrir el programa | Prende el monitoreo de la pista y pon Musa en **Inserts** |

De estos solo he probado Reaper, en Linux y Windows. Los nombres de los menús pueden cambiar con la versión.

En Linux con PipeWire, abre Reaper con `pw-jack reaper`.

Logic, GarageBand y Pro Tools no abren plugins VST3 ni CLAP. Con esos, toca con Musa sin DAW.

## Si algo falla

**macOS dice que está dañada o que no se puede abrir.** Repite el paso 1. Si la carpeta no está en Descargas, escribe `xattr -dr com.apple.quarantine ` con el espacio al final, arrastra la carpeta a la Terminal y dale Enter.

**El plugin no aparece en la Mac.** Pega esto y vuelve a escanear:

```sh
sudo xattr -dr com.apple.quarantine "/Library/Audio/Plug-Ins/VST3/Harmony Musa.vst3" "/Library/Audio/Plug-Ins/CLAP/Harmony Musa.clap"
```

**La app abre, pero no suena.** Revisa que la guitarra esté en la entrada 1 o 2 y que tus monitores usen las salidas 1 y 2. En Mac, entra a **Ajustes del Sistema → Privacidad y seguridad → Micrófono**, prende Harmony Musa y vuelve a abrirla. En Windows, revisa el permiso del micrófono en **Configuración → Privacidad**.

**Oigo la guitarra limpia encima.** Apaga el monitoreo directo de tu interfaz.

**Se siente retraso.** En el DAW baja el buffer a 128 o a 64. En la app de Mac el buffer es fijo.

**Se oye opaca.** Musa ya trae gabinete. Apaga cualquier otro simulador de amplificador o gabinete que esté en el camino.

Si sigue fallando, abre un [issue](https://github.com/cmorillon/Harmony-Musa/issues) con tu sistema, tu DAW y lo que pasó.
