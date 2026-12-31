#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

di() {
    local idioma="${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}"
    case "$idioma" in
        [eE][sS]*) echo "$1" ;;
        *) echo "$2" ;;
    esac
}

uso() {
    di "Uso: ./instalar.sh [--tests] [--limpio]" "Usage: ./instalar.sh [--tests] [--limpio]"
    di "  Instala el plugin en ~/.clap y ~/.vst3, y Musa sin DAW con su entrada del menú." "  Installs the plugin in ~/.clap and ~/.vst3, and the standalone version with its menu entry."
    di "  Desde el código fuente, primero compila todo." "  From the source code, it builds everything first."
    di "  --tests   corre los tests antes de instalar" "  --tests   run the tests before installing"
    di "  --limpio  borra target/ y compila desde cero" "  --limpio  delete target/ and build from scratch"
}

tests=0
limpio=0
for arg in "$@"; do
    case "$arg" in
        --tests) tests=1 ;;
        --limpio) limpio=1 ;;
        -h|--help) uso; exit 0 ;;
        *) uso; exit 1 ;;
    esac
done

paso() { printf '\n\033[1;36m▶ %s\033[0m\n' "$1"; }

if [ -f Cargo.toml ]; then
    command -v cargo >/dev/null || { di "Falta cargo (instala Rust desde https://rustup.rs)" "cargo is missing (install Rust from https://rustup.rs)"; exit 1; }
else
    tests=0
    limpio=0
fi

if [ "$limpio" = 1 ]; then
    paso "$(di "Limpiando compilaciones anteriores" "Cleaning previous builds")"
    cargo clean
fi

if [ "$tests" = 1 ]; then
    paso "$(di "Corriendo tests" "Running tests")"
    cargo test --release --workspace
fi

if [ -f Cargo.toml ]; then
    paso "$(di "Compilando el plugin y Musa sin DAW" "Building the plugin and the standalone version")"
    cargo xtask bundle musa-plugin --release
    cargo build --release -p musa-plugin --features standalone --bin musa
    plugins=target/bundled
    raiz="$PWD"
else
    plugins=.
    raiz="$HOME/.local/lib/musa"
    mkdir -p "$raiz"
    cp -r scripts "$raiz/"
    install -m 755 musa "$raiz/musa"
fi

for f in "$plugins/Harmony Musa.clap" "$plugins/Harmony Musa.vst3"; do
    [ -e "$f" ] || { di "No encuentro $f" "Can't find $f"; exit 1; }
done

paso "$(di "Instalando el plugin en ~/.clap y ~/.vst3" "Installing the plugin in ~/.clap and ~/.vst3")"
mkdir -p ~/.clap ~/.vst3
rm -rf ~/.clap/"Harmony Musa.clap" ~/.vst3/"Harmony Musa.vst3"
cp "$plugins/Harmony Musa.clap" ~/.clap/
cp -r "$plugins/Harmony Musa.vst3" ~/.vst3/

paso "$(di "Creando los comandos" "Creating the commands")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons
ln -sf "$raiz/scripts/musa" ~/.local/bin/musa
ln -sf "$raiz/scripts/musa" ~/.local/bin/Musa
cp scripts/harmony-musa.svg ~/.local/share/icons/harmony-musa.svg
rm -f ~/.local/share/applications/harmony-musa.desktop
sed "s|@RAIZ@|$raiz|g; s|@HOME@|$HOME|g" scripts/musa.desktop > ~/.local/share/applications/musa.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true

case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) di "Aviso: ~/.local/bin no está en tu PATH, agrégalo para usar 'musa' desde la terminal" "Note: ~/.local/bin is not in your PATH, add it to use 'musa' from the terminal" ;;
esac

paso "$(di "Listo" "Done")"
di "  Plugin: ~/.clap/Harmony Musa.clap y ~/.vst3/Harmony Musa.vst3 (en Reaper: re-scan de plugins)" "  Plugin: ~/.clap/Harmony Musa.clap and ~/.vst3/Harmony Musa.vst3 (in Reaper: re-scan plugins)"
di "  Musa:    la pedalera sin DAW, con 'musa' en la terminal o 'Musa' en el menú" "  Musa:    the standalone version, 'musa' in the terminal or 'Musa' in the menu"
