# Octavador y flanger

## Intención

Mientras toca, César extraña dos pedales clásicos que Musa no tiene: un octavador y un flanger. Se suman a la cadena como pedales completos. Se pueden prender, ajustar y guardar en presets hechos a mano, y el Oráculo también los puede usar.

## Metas

- **Octavador** con selector de tipo y dos voces:
  - **Mono**: sigue una nota a la vez. Suena gordo y sintetizado, como los analógicos clásicos.
  - **Poli**: aguanta acordes. Suena a órgano o a doce cuerdas, con un temblor leve.
  - Cada voz tiene su intervalo ajustable hacia arriba o hacia abajo (quintas, octavas, lo que sea).
- **Flanger** con el barrido metálico tipo "jet".
- Los presets existentes siguen funcionando. Los pedales nuevos llegan apagados, porque `validar` ya agrega lo que falta.

## No metas

- No hay un octavador con FFT. Tarda unos 40 ms en responder y eso se siente al tocar.
- No hay armonías que sigan la escala (tipo "tercera mayor en Do"). Los intervalos son fijos en semitonos.
- No se rediseña la fila de pedales. Eso es parte de la pasada de diseño.

## Anti-metas

- Que el octavador o el flanger agreguen una latencia que se sienta al tocar.
- Que un preset viejo suene distinto.
- Que la cadena completa deje de correr holgada en la laptop. El rendimiento de la cadena completa sigue por debajo de 1.5 s por cada 10 s de audio.

## Enfoques considerados

1. **Un octavador con selector Mono/Poli.** Mono usa un divisor analógico, Poli usa granos en una línea de retardo. *Elegido.* Tiene los dos sonidos, responde al instante y gasta poco.
2. **Poli con análisis de frecuencias (FFT).** Los acordes salen más limpios, pero tarda unos 40 ms y gasta más. Descartado por la latencia.
3. **Dos pedales separados.** Hace 12 cajas en la fila y repite controles. Descartado.

## Lo decidido

### Orden de la cadena

Puerta → **Octavador** → Overdrive → Compresor → EQ → Chorus → **Flanger** → Phaser → Trémolo → Delay → Reverb.

El octavador va antes de la distorsión porque necesita la señal limpia para seguir la nota. `PEDALES` pasa a 11.

### Octavador (`octavador`)

| Clave | Nombre | Rango | Defecto | Notas |
|---|---|---|---|---|
| `tipo` | Tipo | 0..1 | 0 | discreto: 0 Mono, 1 Poli |
| `intervalo_1` | Voz 1 | -24..24 | -12 | en semitonos, barra con paso de 1 |
| `nivel_1` | Nivel 1 | 0..1 | 0.7 | |
| `intervalo_2` | Voz 2 | -24..24 | 12 | en semitonos, barra con paso de 1 |
| `nivel_2` | Nivel 2 | 0..1 | 0 | |
| `directo` | Directo | 0..1 | 1 | nivel de la señal original |

- El intervalo no se marca `discreto`, porque los selectores pintan un botón por opción y 49 no caben. Usa barra con paso de 1 y el DSP redondea.
- Se muestra corto, con su nombre musical cuando lo tiene: "-12 octava", "+7 quinta", "-5 cuarta", "0 unísono", "+2".

- **Mono:**
  - Su circuito solo hace octavas (-24, -12, 0, +12, +24). Una voz con otro intervalo usa el motor de Poli.
  - Filtra la señal para quedarse con la fundamental.
  - Un flip-flop cambia de signo en cada cruce por cero, lo que da una cuadrada a f/2. Un segundo flip-flop da f/4. Se multiplica por la envolvente de la entrada y se suaviza con un pasa-bajos.
  - La octava aguda se saca rectificando la señal en onda completa y quitando la componente DC. +24 se saca rectificando otra vez.
- **Poli:**
  - Usa un desplazador de tono por granos: dos cabezas de lectura con ventanas cruzadas sobre una línea de retardo, una pareja por voz.
  - Cada voz corre a 2^(intervalo/12): ×0.5 para una octava abajo, ×1.5 para una quinta arriba.
  - Grano de unos 30 ms o menos.
- Al cambiar de tipo no debe haber golpe audible.

### Flanger (`flanger`)

| Clave | Nombre | Rango | Defecto |
|---|---|---|---|
| `velocidad_hz` | Velocidad | 0.05..5 | 0.3 |
| `profundidad` | Profundidad | 0..1 | 0.7 |
| `realimentacion` | Realimentación | 0..0.9 | 0.5 |
| `mezcla` | Mezcla | 0..1 | 0.5 |

- Reusa el patrón del chorus: línea de retardo, `leer_interpolado` y LFO con desfase estéreo.
- El retardo barre entre unos 0.5 y 8 ms.
- La realimentación lleva un límite suave para que nunca se dispare.

### Integración

- **Catálogo:** `PedalId::Octavador` y `PedalId::Flanger` con sus `PedalSpec`. Las descripciones van en español y sin punto y coma en el texto de la interfaz.
- **Plugin:**
  - parámetros `modo_octavador` y `modo_flanger`;
  - `MusaParams::modo`;
  - `NOMBRES_PEDALES`;
  - la etiqueta del tipo (Mono/Poli) en `ajustes.rs`;
  - `Cadena::completa`.
- **Oráculo:** el esquema y `describir_para_llm` los toman solos. Se agrega una línea de guía en `prompt.rs` y los dos pedales al ejemplo.
- **README:** se agregan a la lista de pedales.

## Lo que queda al constructor

- Las frecuencias exactas de los filtros del modo Mono y la forma de la ventana de los granos.
- El retardo exacto del flanger y la curva del LFO.
- Las pruebas siguen el patrón de cada pedal:
  - identidad con mezcla en cero (en el octavador: `directo` 1 y lo demás en 0);
  - estable con ruido;
  - sin asignaciones en `procesar`;
  - y que el efecto modifique la señal.
- Para el octavador Mono, comprobar que un seno de 220 Hz produce energía cerca de 110 Hz.
- Para el octavador Poli, comprobar que la voz en +7 lleva un seno de 220 Hz cerca de 330 Hz.
