# Familias de pedales: tipos de distorsión, delay y reverb

## Intención

César quiere variedad dentro de cada efecto: "varios pedales pero de un efecto". No tiene sonidos concretos en mente. Busca poder explorar, y la lista de tipos de abajo es una propuesta que él aprobó completa.

Cada tipo debe sonar distinto de verdad, no ser un ajuste guardado del mismo motor. Elegir tipo debe ser tan fácil como en el octavador: un selector dentro del mismo pedal.

## Metas

- **Distorsión (pedal Overdrive)**, 6 tipos: Boost, Overdrive, Crunch, Distorsión, Fuzz y Metal.
  - Perillas nuevas: Graves, Medios y Nivel.
- **Delay**, 4 tipos:
  - **Digital:** el actual.
  - **Cinta:** cada repetición es más oscura, ondula y satura suave.
  - **Reversa:** la repetición suena al revés.
  - **Modulado:** las repeticiones llevan un chorus suave.
- **Reverb**, 5 tipos:
  - **Sala:** la actual.
  - **Placa:** brillante y densa.
  - **Resorte:** el "boing" del ampli de surf.
  - **Shimmer:** la cola sube una octava.
  - **Modulada:** reverb con chorus, amplia y que flota.
- Todo preset existente, del Oráculo o hecho a mano, suena igual que antes.
- Se entrega por partes, cada una usable: 1) distorsión, 2) delay, 3) reverb.

## No metas

- Pedales separados por tipo. La fila se queda en 11 cajas.
- Simular modelos comerciales con nombre (Tube Screamer, Big Muff, etc.). Los tipos son caracteres genéricos.
- Rediseñar la fila de pedales o el panel. Eso es la pasada de diseño, aparte.
- Conservar la cola del tipo anterior al cambiar de tipo.

## Anti-metas

- Un preset viejo que cambie de sonido.
- Una perilla que no hace nada en el tipo elegido y aun así se ve.
- Un golpe o clic fuerte al cambiar de tipo mientras suena.
- Que la laptop no aguante. `cadena_completa_rendimiento` debe quedar en menos de 1.5 s por 10 s de audio, también con Delay Cinta y Reverb Shimmer encendidos. El shimmer es el de mayor riesgo, por llevar granos dentro del lazo.

## Enfoques considerados

1. **Selector de Tipo dentro de cada pedal, con un motor por tipo.** *Elegido.*
   - Cada tipo suena distinto de verdad.
   - La fila no crece.
   - Se cambia de tipo con un fundido.
2. **Un pedal por tipo.** Descartado.
   - La fila llegaría a unas 22 cajas.
   - Permite dos delays a la vez, cosa que nadie pidió.
3. **Tipos como ajustes guardados del motor actual.** Descartado.
   - Una sala no se vuelve resorte moviendo perillas, ni un delay normal se vuelve reversa.

## Lo decidido

### Selector de tipo

- La clave del parámetro es `tipo` en Delay y Reverb. En la distorsión se queda `modo`, ver Compatibilidad.
- **Mi decisión:** cuando hay más de 3 opciones, el selector es un menú desplegable, como el de Entrada/Salida. Los botones lado a lado no caben en el ancho de una perilla.
- **Mi decisión:** cada parámetro puede declarar a qué tipos aplica. El panel solo muestra los que aplican al tipo elegido. Ejemplo: Brillo solo aparece en Shimmer.
- **Mi decisión:** las etiquetas de opciones se buscan por pedal y clave (`opciones(id, clave)`), no solo por clave, porque `tipo` ya significa Mono/Poli en el octavador.
- Al cambiar de tipo hay un fundido de unos 30 ms de la salida vieja a la nueva. El motor nuevo arranca vacío.

### Distorsión

| Clave | Nombre | Rango | Defecto | Notas |
|---|---|---|---|---|
| `ganancia_db` | Ganancia | 0..45 | 18 | igual que hoy |
| `tono` | Tono | 0..1 | 0.5 | igual que hoy |
| `mezcla` | Mezcla | 0..1 | 1 | igual que hoy |
| `modo` | Tipo | 0..5 | 1 | menú: Boost, Overdrive, Crunch, Distorsión, Fuzz, Metal |
| `graves_db` | Graves | -12..12 | 0 | estante bajo después del recorte |
| `medios_db` | Medios | -12..12 | 0 | campana en medios después del recorte |
| `nivel_db` | Nivel | -12..12 | 0 | volumen de salida del pedal |

- Boost, Overdrive y Metal son los caracteres actuales, sin cambios de sonido. Metal es el actual "Distorsión/Metal".
- **Crunch:** saturación de ampli, asimétrica, con menos ganancia interna que Distorsión y graves más sueltos.
- **Distorsión:** recorte duro tipo diodo, más ganancia que Overdrive y más medios que Metal.
- **Fuzz:** recorte casi cuadrado, mucha ganancia, graves gordos y sin pasa-altos previo fuerte.
- Con Graves, Medios y Nivel en 0, la salida es idéntica a la de hoy en cada tipo existente.
- Se conserva el antialiasing actual: tanh con antiderivada y sobremuestreo ×2.

### Delay

| Clave | Nombre | Rango | Defecto | Aplica a |
|---|---|---|---|---|
| `tipo` | Tipo | 0..3 | 0 | todos (Digital, Cinta, Reversa, Modulado) |
| `tiempo_ms` | Tiempo | 50..1500 | 350 | todos |
| `realimentacion` | Repeticiones | 0..0.95 | 0.4 | todos |
| `mezcla` | Mezcla | 0..1 | 0.35 | todos |
| `ping_pong` | Ping-pong | 0..1 | 0 | todos |

- **Cinta:**
  - pasa-bajos en el lazo, para que cada repetición sea más oscura;
  - saturación suave en el lazo;
  - wow y flutter: dos LFO lentos que mueven el tiempo de lectura de forma sutil.
- **Reversa:**
  - graba segmentos del largo de `tiempo_ms` y reproduce cada segmento al revés;
  - cada segmento lleva una ventana que lo funde en los bordes;
  - la realimentación vuelve a pasar la repetición. **Mi decisión:** todas las repeticiones siguen al revés.
- **Modulado:** un LFO de unos 0.5 Hz mueve el tiempo de lectura unos pocos ms, y lleva un pasa-bajos suave.

### Reverb

| Clave | Nombre | Rango | Defecto | Aplica a |
|---|---|---|---|---|
| `tipo` | Tipo | 0..4 | 0 | todos (Sala, Placa, Resorte, Shimmer, Modulada) |
| `tamano` | Tamaño | 0..1 | 0.6 | todos |
| `amortiguacion` | Amortiguación | 0..1 | 0.4 | todos |
| `mezcla` | Mezcla | 0..1 | 0.3 | todos |
| `brillo` | Brillo | 0..1 | 0.5 | solo Shimmer: cuánto sube a la octava |

- **Placa:** difusores pasa-todo de entrada y un tanque con realimentación cruzada, al estilo Dattorro. Es más brillante y densa que la Sala.
- **Resorte:**
  - cadena de pasa-todo dispersivos que hacen el "chirp";
  - lazo de unos 30 a 40 ms;
  - banda limitada aproximadamente entre 150 Hz y 5 kHz.
- **Shimmer:**
  - una reverb densa con un desplazador de tono +12 en el lazo de realimentación;
  - reusa el desplazador por granos alineados del octavador, extraído a un módulo compartido.
- **Modulada:** el motor de Sala o Placa con líneas internas moduladas por LFO lentos, para el efecto chorus.

### Compatibilidad de presets

- Hoy `modo` de la distorsión es 0 Boost, 1 Overdrive, 2 Metal. El nuevo orden del menú es 0 Boost, 1 Overdrive, 2 Crunch, 3 Distorsión, 4 Fuzz, 5 Metal.
- `VERSION_PRESET` pasa a 2.
- Un preset con versión menor a 2 y `modo` 2 se migra a 5 al cargarse.
- **Mi decisión:** la migración vive en `musa-catalogo`, en una función que también llama a `validar`. Se usa en todas las rutas de carga:
  - `listar_presets`;
  - el estado persistido del plugin, en `lib.rs`;
  - la recarga de la GUI.
- **Mi decisión:** al migrar, la versión del preset sube a 2 en memoria, y se guarda así en el próximo guardado. Si no, un preset v1 en el que luego eliges Crunch (2) se volvería Metal al recargar. Corre en los dos lados que une `presets::fusionar`: disco y estado guardado del plugin. También cubre las lecturas de presets de `gui.rs`.
- Delay y Reverb sin `tipo` reciben 0 (Digital y Sala), que son los motores actuales. No hace falta migrarlos.
- El Oráculo:
  - el prompt cambia "overdrive modo 2" por "modo 5";
  - se agrega una línea de guía para cada tipo nuevo;
  - el esquema se actualiza solo desde el catálogo.

## Lo que queda al constructor

- Coeficientes, frecuencias, tiempos de los LFO y largos de las líneas de cada tipo.
- Cómo organizar el código: un archivo por pedal con submotores, o un archivo por tipo.
- Calibrar la ganancia de cada tipo nuevo para que, con perillas por defecto, suene más o menos al mismo volumen que los tipos vecinos.
- **Pruebas por tipo nuevo:**
  - estable con ruido;
  - sin asignaciones en `procesar`;
  - que modifique la señal;
  - una prueba de carácter propia: la reversa produce energía antes del ataque invertido, el resorte tiene dispersión, el shimmer tiene energía en la octava de arriba y la cinta oscurece las repeticiones sucesivas.
- **Pruebas generales:**
  - el preset migrado suena idéntico;
  - cambiar de tipo no da golpe;
  - el panel solo muestra perillas que aplican.
