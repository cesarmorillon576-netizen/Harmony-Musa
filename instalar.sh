#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

uso() {
    echo "Uso: ./instalar.sh [--tests] [--limpio]"
    echo "  Compila el plugin y Musa sin DAW, instala el plugin en ~/.clap y ~/.vst3,"
    echo "  crea el comando 'musa' y su entrada del menú."
    echo "  --tests   corre los tests antes de instalar"
    echo "  --limpio  borra target/ y compila desde cero"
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

command -v cargo >/dev/null || { echo "Falta cargo (instala Rust desde https://rustup.rs)"; exit 1; }

if [ "$limpio" = 1 ]; then
    paso "Limpiando compilaciones anteriores"
    cargo clean
fi

if [ "$tests" = 1 ]; then
    paso "Corriendo tests"
    cargo test --release --workspace
fi

paso "Compilando el plugin"
cargo xtask bundle musa-plugin --release

paso "Instalando el plugin en ~/.clap y ~/.vst3"
mkdir -p ~/.clap ~/.vst3
rm -rf ~/.clap/"Harmony Musa.clap" ~/.vst3/"Harmony Musa.vst3"
cp "target/bundled/Harmony Musa.clap" ~/.clap/
cp -r "target/bundled/Harmony Musa.vst3" ~/.vst3/

paso "Compilando Musa sin DAW"
cargo build --release -p musa-plugin --features standalone --bin musa

paso "Creando los comandos"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons
ln -sf "$PWD/scripts/musa" ~/.local/bin/musa
ln -sf "$PWD/scripts/musa" ~/.local/bin/Musa
cp scripts/harmony-musa.svg ~/.local/share/icons/harmony-musa.svg
rm -f ~/.local/share/applications/harmony-musa.desktop
sed "s|@RAIZ@|$PWD|g; s|@HOME@|$HOME|g" scripts/musa.desktop > ~/.local/share/applications/musa.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true

case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "Aviso: ~/.local/bin no está en tu PATH; agrégalo para usar 'musa' desde la terminal" ;;
esac

paso "Listo"
echo "  Plugin: ~/.clap/Harmony Musa.clap y ~/.vst3/Harmony Musa.vst3 (en Reaper: re-scan de plugins)"
echo "  Musa:    la pedalera sin DAW, con 'musa' en la terminal o 'Musa' en el menú"
