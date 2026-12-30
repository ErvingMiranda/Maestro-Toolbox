#!/usr/bin/env bash
# Compila los comandos y crea el instalador de este sistema. Uso: scripts/empaquetar.sh [opciones de `tauri build`]
set -euo pipefail
cd "$(dirname "$0")/.."
target=$(rustc -vV | sed -n 's/^host: //p')
exe=; [[ $target == *windows* ]] && exe=.exe
# En Windows, los comandos llevan dentro lo que necesitan de Visual C++: un equipo recién instalado no lo tiene.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static"
cargo build --release --locked -p maestro-cli
unset CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS # la ventana ya lo resuelve Tauri
for name in mst maestro; do
  if grep -qai 'vcruntime140' "target/release/$name$exe"; then echo "$name$exe no arrancaría sin Visual C++"; exit 1; fi
done
mkdir -p app/bin
for name in mst maestro; do cp "target/release/$name$exe" "app/bin/$name-$target$exe"; done
cd app
npx --yes @tauri-apps/cli@2.13.1 build --config tauri.bundle.json "$@"
