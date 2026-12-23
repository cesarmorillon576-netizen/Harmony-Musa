# Gabinete de bajo y gabinete por preset

## Intención

César conecta también su bajo. El gabinete actual imita una bocina de guitarra y corta abajo de 75 Hz, así que se come el bajo. Quiere las dos posibilidades y que cada preset recuerde la suya, para no tener que acordarse de cambiarla.

## Lo decidido

- **Opciones de gabinete:** guitarra, bajo o apagado.
- **Bocina de bajo:**
  - pasa-altos de 35 Hz;
  - realce de unos 80 Hz;
  - un poco menos de medios bajos alrededor de 500 Hz;
  - pasa-bajos alrededor de 4 kHz.
- **Se guarda en cada preset:**
  - El campo es `gabinete`: `"guitarra"`, `"bajo"` o `"apagado"`.
  - Si falta, vale `"guitarra"`, así que los presets viejos y los del Oráculo suenan igual que hoy.
- **El botón de la cabecera:**
  - Recorre Gabinete: guitarra → bajo → off.
  - Cambia el preset vigente y marca "Cambios sin guardar". Se guarda con **Guardar**.
- **Sin golpes:** cambiar entre guitarra y bajo se funde en unos 30 ms, y prender o apagar ya se funde hoy.
- **Lo que se quita:**
  - El parámetro global `gabinete` del plugin.
  - El campo `gabinete` de `solo.json`. El que ya exista en el archivo se ignora.

## Enfoques considerados

- **Botón general:** es más simple, pero se olvida al cambiar de instrumento. César eligió por preset.

## Lo que queda al constructor

- Los valores exactos de los filtros de la bocina de bajo.
