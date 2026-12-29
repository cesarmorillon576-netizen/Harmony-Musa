# Teatro y ánfora: rediseño de la ventana

Referencia visual y de movimiento: `2026-12-23-teatro-y-anfora/musa-final.html`. Lo que se ve ahí manda sobre este texto.

## Intención

La ventana es el programa de una obra: banda granate con el preset, un teatro que mide el volumen y un ánfora por la que baja la señal. Poco texto. Todo lo que se mueve responde al sonido real de la guitarra.

## Composición

- **Arriba:** lira, MUSA, ganancia de entrada con púa, y los íconos de afinador, nuevo y recargar con su nombre al pasar el mouse.
- **Banda:** ícono y nombre del preset, gabinete (abre una ventana flotante con los ocho modelos y Off, que se queda abierta al elegir y cierra con Esc, clic afuera o el mismo botón) y Guardar, que solo aparece con cambios pendientes.
- **Tres zonas:** lista de presets, ánfora con los 11 pedales, y perillas del pedal elegido con su interruptor.
- El primer clic en una franja la elige. El segundo la prende o la apaga.
- El afinador ocupa la zona de las perillas.
- Entrada y salida de audio se eligen desde un ícono en la barra de arriba, solo en Musa sin DAW.
- El nombre del preset se edita con clic sobre él.
- Desaparecen los botones auto, on y off. El interruptor cambia el preset vigente. Los parámetros de modo siguen existiendo para automatizar desde un DAW.
- La ventana sigue cualquier tamaño, con mínimo de 840 por 600, y crece en proporción en pantallas grandes.

## Movimiento con la señal real

Cada pedal publica un pulso por bloque de audio, sin asignar memoria ni bloquear. La ventana lo lee y lo suaviza.

| Figura | Qué la mueve |
|---|---|
| Puerta | cuánto está abierta |
| Octavador | nivel y tono de la nota que sigue |
| Overdrive | cuánto está saturando |
| Compresor | cuánto está apretando |
| EQ | energía de graves, medios y agudos |
| Chorus, Flanger, Phaser | la fase real de su barrido |
| Trémolo | el volumen de ese instante |
| Delay | cada eco cuando suena |
| Reverb | el nivel de la cola |

- El público salta en las gradas con lo que se toca: graves a la izquierda, agudos a la derecha (24 bandas de 40 Hz a 3.5 kHz). El brinco nace junto al escenario y sube 12 ms por fila. En silencio se quedan sentados.
- Los pedales prendidos responden todos a la vez, con un solo suavizado corto. Solo Delay y Reverb siguen después de la nota.
- Los tipos de cada efecto se ven todos juntos, como botones arriba de las perillas.
- Tras unos segundos de silencio aparece la lira en el escenario.
- Un pedal apagado queda quieto.
- La biblioteca de ventanas dibuja siempre a la velocidad de la pantalla, así que el ahorro en silencio queda fuera.

## Límites

- El rediseño visual no cambia el sonido. Los cambios de sonido van aparte, con sus propias pruebas.
- El costo extra en el hilo de audio es menor a 1 % de un núcleo.
- La versión oscura queda para después.

## Segunda etapa: el Oráculo dentro de Musa

- El ícono + ofrece dos caminos: a mano o al Oráculo. La aplicación separada se retira cuando este funcione.
- Al pedir un sonido, el escenario se llena de humo y el ánfora se pinta con los pedales elegidos.
- El ícono del preset lo dibuja Musa. Pintarlo con FastSD queda pendiente. Sin voz.
- El modelo llena una receta corta (estilo, distorsión, espacio, brillo, nombre) y Musa la convierte en valores de pedal.
- El trabajo corre fuera del hilo de la ventana y del de audio.

## Configuración

Un engrane en la barra de arriba abre la configuración en la zona de las perillas.

- **Audio:** entrada y salida, solo en Musa sin DAW.
- **Oráculo:** detecta Ollama (instalado, encendido, modelos), LM Studio en el puerto 1234 y llama.cpp en el 8080. Se elige el modelo de la lista y se prueba con un botón.
- Si Ollama está apagado se enciende al usarlo y se apaga al terminar, solo si lo encendió Musa.
- Sin IA local se usa una API key, si la hay. Si tampoco, se dice en una línea y lo demás sigue funcionando.
