#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
bindgen=${WASM_BINDGEN:-wasm-bindgen}
target_dir=${CARGO_TARGET_DIR:-target}
version=$(awk '$0 == "name = \"wasm-bindgen\"" { getline; gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
if [ "$("$bindgen" --version)" != "wasm-bindgen $version" ]; then
    echo "Install wasm-bindgen-cli $version or set WASM_BINDGEN to that executable." >&2
    exit 1
fi

# Keep Wasm feature metadata until wasm-bindgen has read it.
CARGO_PROFILE_RELEASE_STRIP=none cargo build --locked --release --target wasm32-unknown-unknown --target-dir "$target_dir"
mkdir -p dist/web
"$bindgen" --target web --no-typescript --remove-name-section --out-name editor --out-dir dist/web \
    "$target_dir/wasm32-unknown-unknown/release/nihime.wasm"
cp web/index.html web/bridge.js LICENSE assets/*OFL.txt assets/mark.svg dist/web/
python3 scripts/notices.py wasm32-unknown-unknown > dist/web/THIRD_PARTY_NOTICES.txt
echo "Built dist/web"
