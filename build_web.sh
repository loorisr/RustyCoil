#!/usr/bin/env bash
# Builds the web interface: WASM module in web/pkg/.
# Usage: ./build_web.sh [--serve [PORT]]
set -euo pipefail
cd "$(dirname "$0")"

cargo build --target wasm32-unknown-unknown --release -p coil_wasm
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
  target/wasm32-unknown-unknown/release/coil_wasm.wasm
if command -v wasm-opt >/dev/null; then
  # An old binaryen may reject features of the module: keep it unoptimized
  # rather than failing the build.
  if wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
      web/pkg/coil_wasm_bg.wasm -o web/pkg/coil_wasm_bg.opt.wasm; then
    mv web/pkg/coil_wasm_bg.opt.wasm web/pkg/coil_wasm_bg.wasm
  else
    rm -f web/pkg/coil_wasm_bg.opt.wasm
    echo "warning: wasm-opt failed, module left unoptimized" >&2
  fi
fi

echo "OK: web/ ready ($(du -h web/pkg/coil_wasm_bg.wasm | cut -f1) of WASM)"

if [[ "${1:-}" == "--serve" ]]; then
  port="${2:-8080}"
  echo "http://localhost:$port"
  python3 -m http.server "$port" --directory web
fi
