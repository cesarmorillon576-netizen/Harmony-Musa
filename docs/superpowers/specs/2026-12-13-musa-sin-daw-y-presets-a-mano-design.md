# Musa sin DAW y presets a mano

Fecha: 2026-12-13. Primer proyecto de cuatro: (1) este, (2) familia de distorsiones con más parámetros, (3) claridad y presencia del sonido, (4) pasada de diseño visual. Los otros tres tendrán su propio diseño.

## Intención

César quiere armar sus propios presets sin pedírselos a Qwen, oyendo el sonido mientras los arma, y poder usar Musa sin abrir un DAW. Hoy todos los presets nacen de Qwen en la app (con icono de FastSD) y el plugin solo edita presets que ya existen. Además borró la voz (Pocket TTS) para liberar espacio, así que crear presets no debe depender de modelos de IA.

## Metas

- Un programa **Musa** que corre solo: toma la guitarra de la interfaz de audio por PipeWire y saca el sonido por la salida elegida. Es el mismo plugin con la misma ventana, así que todo lo que se haga ahí funciona igual dentro de Reaper.
- Un selector de **entrada** y **salida** en la cabecera de la ventana, visible solo en el modo sin DAW. Cambiar la selección reconecta en vivo, sin reiniciar el programa.
- Un botón **Nuevo** que crea un preset desde cero, listo para editarse con el panel de pedales que ya existe.
- Un **icono generado por el propio Musa** para los presets hechos a mano, al estilo de la cerámica griega del resto de la interfaz, sin FastSD.

## No metas

- La app de Qwen no cambia. Sigue generando presets con IA y no procesa audio.
- No se juntan la app y el plugin en una sola ventana (posible más adelante).
- No se soporta otro sistema de audio que PipeWire en Linux para el selector en vivo.
- No se tocan los efectos ni su sonido (son los proyectos 2 y 3).

## Anti metas

- Que crear un preset dependa de Ollama, FastSD o la voz.
- Que la ventana dentro de Reaper cambie o se rompa: el selector de audio no debe aparecer ahí.
- Que el hilo de audio reserve memoria (las pruebas con `assert_no_alloc` deben seguir pasando).
- Que un preset hecho a mano sea distinto en formato a uno de Qwen: misma carpeta, mismo `preset.json`, mismo nombre de archivo de icono.

## Restricciones

- Linux Mint con PipeWire. César toca directo con iRig analógico, sin amplificador.
- Mínimo de RAM y de espacio en disco.
- Código sin comentarios. Docs del repo en tono neutral. César hace los commits.
- Se reutiliza lo que ya existe: `musa_catalogo::{Preset, PedalConfig, validar, slug, escribir_preset_atomico}`, `presets::dir_presets`, el panel de edición y `guardar` del plugin.

## Enfoques considerados

1. **El plugin como programa propio con el modo standalone de nih-plug** (elegido). nih-plug ya trae `nih_export_standalone` (feature `standalone`, backends JACK y ALSA por cpal). Los pedales en `musa-plugin/src/dsp/` no dependen del DAW. Costo bajo para correr sin DAW, medio para Nuevo e icono. Una sola ventana y un solo código de audio para DAW y sin DAW.
2. **Que la app suene.** La app abriría entrada y salida de audio y correría los pedales. Costo alto: hilo de audio en tiempo real, manejo de dispositivos, calibración de la puerta y duplicar todos los controles de los pedales. Descartado.

César eligió el 1.

## Diseño

### Musa sin DAW

- Se activa la feature `standalone` de nih-plug y se agrega un binario `musa` que llama `nih_export_standalone::<Musa>()`.
- Backend: JACK a través de PipeWire (`pw-jack`), porque permite conectar puertos en vivo y la latencia la maneja el quantum de PipeWire que ya está configurado. El lanzador fija el backend; César no escribe opciones a mano.
- Nombres (decisión de César): la pedalera sin DAW se llama **Musa** y se queda con el comando `musa`, los enlaces `~/.local/bin/musa` y `~/.local/bin/Musa` y la entrada «Musa» del menú. La app de Qwen pasa a llamarse **Oráculo** (por el oráculo de Delfos, que responde lo que le pides). Se actualizan `scripts/`, el `.desktop` de la app, `instalar.sh` y el README.
- Lanzador: el script `musa` y su `.desktop`. Al arrancar, Musa se conecta a la última entrada y salida elegidas.
- Estado sin DAW: nih-plug no guarda el estado del plugin en modo standalone, así que Musa guarda por su cuenta la ganancia de entrada, el gabinete y el último preset (junto con los puertos, en `~/.config/musa/`) y los restaura al arrancar. Dentro de Reaper no cambia nada: ahí lo sigue guardando el proyecto.
- El modo sin DAW se reconoce por una marca que pone el binario standalone antes de arrancar (por ejemplo una variable de entorno). La ventana solo muestra el selector con esa marca.

### Selector de entrada y salida

- En la cabecera, a la izquierda de Recargar: **Entrada ▾** y **Salida ▾**.
- La lista de puertos sale de PipeWire (`pw-link -o` para capturas, `pw-link -i` para reproducciones), con nombres legibles.
- Elegir conecta con `pw-link` y desconecta la conexión anterior. Esto ocurre en el hilo de la interfaz, nunca en el de audio.
- La elección se guarda (por ejemplo en `~/.config/musa/audio.toml`) y se reaplica al arrancar.
- Si la interfaz no está conectada, el selector lo dice y Musa sigue abierto sin sonido de entrada.

### Límite de presets

- Hoy `MAXIMO_PRESETS = 32` en `musa-plugin/src/presets.rs` limita la lista y el rango del parámetro `preset` (0 a 31). Ya hay 30 presets en disco.
- Decisión de César: subir el límite a 128. Efecto conocido: el parámetro `preset` cambia de rango y Reaper lo guarda, así que un proyecto viejo puede abrir con otro preset elegido la primera vez.

### Nuevo preset

- Botón **Nuevo** junto a Recargar, en DAW y sin DAW.
- Crea un `Preset` con:
  - `version` igual a la de los presets actuales, `id` nuevo, `creado` con la fecha.
  - `nombre`: «Mi sonido» con número si ya existe, editable.
  - `descripcion`: vacía o «Hecho a mano».
  - `peticion_original`: vacía.
  - `pedales`: todos apagados con sus valores por defecto del catálogo, excepto la **puerta de ruido encendida**, porque sin puerta la entrada directa ruge.
- Lo escribe en `dir_presets()/<slug del nombre>/` con `escribir_preset_atomico`, lo agrega a la lista, lo selecciona y abre el panel de edición.
- El nombre se edita en un campo dentro del panel de edición. Renombrar actualiza `nombre`. Si la carpeta cambia de nombre o no, lo decide el constructor, cuidando no perder el icono ni chocar con otro preset.
- Guardar usa la función `guardar` que ya existe (valida, escribe, recalibra el volumen).

### Icono hecho por Musa

- Un PNG en la misma ruta y tamaño que los de FastSD (`icono.png` dentro de la carpeta del preset), para que el carrusel y la app lo muestren sin cambios.
- Estilo de cerámica de figuras rojas: fondo negro, motivo en terracota, borde con greca, igual que la paleta Delfos de la interfaz.
- El motivo depende del nombre de forma estable (el mismo nombre da el mismo icono): por ejemplo un hash elige entre una lira, un ánfora, una ola o un sol, y su variación.
- Se genera al crear el preset y al renombrar un preset hecho a mano. Un preset es hecho a mano si su `peticion_original` está vacía. Nunca se sobrescribe el `icono.png` de un preset de Qwen: si se renombra, conserva su icono de FastSD. Si un preset no tiene icono, Musa le dibuja uno.

## Lo que queda al constructor

- La estructura exacta del binario (crate nuevo o `[[bin]]` en `musa-plugin`) y cómo se pasa el backend.
- Cómo leer los puertos de PipeWire y qué nombres mostrar.
- El dibujo concreto de cada motivo del icono y cuántas variantes hay.
- Si renombrar mueve la carpeta del preset.
- Pruebas: crear un preset nuevo (formato, puerta encendida, se lee con `leer_preset`), el icono es estable para el mismo nombre, y las pruebas de audio sin reservar memoria siguen pasando.
