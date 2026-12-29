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

if [ -f Cargo.toml ]; then
    command -v cargo >/dev/null || { echo "Falta cargo (instala Rust desde https://rustup.rs)"; exit 1; }
else
    tests=0
    limpio=0
fi

if [ "$limpio" = 1 ]; then
    paso "Limpiando compilaciones anteriores"
    cargo clean
fi

if [ "$tests" = 1 ]; then
    paso "Corriendo tests"
    cargo test --release --workspace
fi

if [ -f Cargo.toml ]; then
    paso "Compilando el plugin y Musa sin DAW"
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
    [ -e "$f" ] || { echo "No encuentro $f"; exit 1; }
done

paso "Instalando el plugin en ~/.clap y ~/.vst3"
mkdir -p ~/.clap ~/.vst3
rm -rf ~/.clap/"Harmony Musa.clap" ~/.vst3/"Harmony Musa.vst3"
cp "$plugins/Harmony Musa.clap" ~/.clap/
cp -r "$plugins/Harmony Musa.vst3" ~/.vst3/

paso "Creando los comandos"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons
ln -sf "$raiz/scripts/musa" ~/.local/bin/musa
ln -sf "$raiz/scripts/musa" ~/.local/bin/Musa
cp scripts/harmony-musa.svg ~/.local/share/icons/harmony-musa.svg
rm -f ~/.local/share/applications/harmony-musa.desktop
sed "s|@RAIZ@|$raiz|g; s|@HOME@|$HOME|g" scripts/musa.desktop > ~/.local/share/applications/musa.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true

case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "Aviso: ~/.local/bin no está en tu PATH; agrégalo para usar 'musa' desde la terminal" ;;
esac

paso "Listo"
echo "  Plugin: ~/.clap/Harmony Musa.clap y ~/.vst3/Harmony Musa.vst3 (en Reaper: re-scan de plugins)"
echo "  Musa:    la pedalera sin DAW, con 'musa' en la terminal o 'Musa' en el menú"
