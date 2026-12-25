#!/usr/bin/env bash
# Compila los comandos y crea el instalador de este sistema. Uso: scripts/empaquetar.sh [opciones de `tauri build`]
set -euo pipefail
cd "$(dirname "$0")/.."
target=$(rustc -vV | sed -n 's/^host: //p')
exe=; [[ $target == *windows* ]] && exe=.exe
cargo build --release --locked -p maestro-cli
mkdir -p app/bin
for name in mst maestro; do cp "target/release/$name$exe" "app/bin/$name-$target$exe"; done
cd app
npx --yes @tauri-apps/cli@2.13.1 build --config tauri.bundle.json "$@"
