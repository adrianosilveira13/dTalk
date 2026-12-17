#!/usr/bin/env bash
# The local help viewer is optional for the client.
set -euo pipefail
cd "$(dirname "$0")/.."
args=()
output=dist/GuiaFluxo.exe
case "${1:-}" in
  --test|--teste) args=(--cfg guia_teste); output=dist/Guia-Teste.exe ;;
  "") ;;
  *) echo "Usage: scripts/build_guide.sh [--test]" >&2; exit 2 ;;
esac
python3 scripts/render_guide.py
x86_64-w64-mingw32-windres -i dist/guia/guia.rc -O coff -o dist/guia.o
rustc docs/pt-BR/guide/main.rs --edition 2024 "${args[@]}" --target x86_64-pc-windows-gnu \
  -C opt-level=s -C strip=symbols -C linker=x86_64-w64-mingw32-gcc \
  -C link-arg="$PWD/dist/guia.o" --remap-path-prefix="$HOME=/build" -o "$output"
