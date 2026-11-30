#!/usr/bin/env bash
# Build the Chrome/Edge extension into dist/extension (and dist/quibble-extension.zip).
#
# Needs: Rust, the wasm32 target, and wasm-pack.
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-pack
set -euo pipefail
cd "$(dirname "$0")/.."

echo "→ compiling quibble-core to WebAssembly"
wasm-pack build crates/quibble-wasm --target web --release --out-dir ../../ui/core --no-typescript ${QUIBBLE_WASM_FEATURES:+--features "$QUIBBLE_WASM_FEATURES"}
rm -f ui/core/.gitignore ui/core/package.json ui/core/README.md

echo "→ assembling dist/extension"
rm -rf dist/extension dist/quibble-extension.zip
mkdir -p dist/extension
cp -R extension/. dist/extension/
cp -R ui dist/extension/ui

if command -v zip >/dev/null; then (cd dist/extension && zip -qr ../quibble-extension.zip .); echo "→ dist/quibble-extension.zip"; fi
echo "Done. Load dist/extension via chrome://extensions or edge://extensions → Developer mode → Load unpacked."
