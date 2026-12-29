#!/bin/bash
# Local development only. No dictionaries or models are copied into app packages.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
dest="$root/target/nihime-ime"
mkdir -p "$dest"
cd "$dest"
fetch() {
  if ! test -f "$1"; then
    curl -fLsS --max-time 300 -o "$1.part" "$2"
    echo "$3  $1.part" | shasum -a 256 -c -
    mv "$1.part" "$1"
  else
    echo "$3  $1" | shasum -a 256 -c -
  fi
}
fetch ak.tar.gz https://github.com/akaza-im/akaza/releases/download/v2026.1229.0/akaza-default-model.tar.gz 8a835ddcbb4b9182c31a744b17604a559718e938318b6d17b2dc56ffc768d176
fetch z.gguf https://huggingface.co/Miwa-Keita/zenz-v3.2-small-gguf/resolve/ef3e66e3665fe6a19598e6578e9b88a994b647fd/ggml-model-Q5_K_M.gguf 29c223d4c23327b80fd13ebb5ab2555057a46317997d5da391584ffbef0db673
fetch z.zip https://github.com/azooKey/AzooKeyKanaKanjiConverter/releases/download/zenz-backend-v4/ZenzBackend.xcframework.zip cb0b60fa6dd2ea8f8284dee3ece874a518691fe4adcb18af94f488e891a1d26a
fetch SKK-JISYO.L https://raw.githubusercontent.com/skk-dev/dict/0a164e6b990c5eb5b59eb7d8789f08865dc2f644/SKK-JISYO.L c791f578d1b4040fce282db29bc22b2cc7ea46f83e269fab2e0fa779e2967e40
tar xzf ak.tar.gz
unzip -qo z.zip 'ZenzBackend.xcframework/macos-*/*'
rev=a468d632981f3e973da296e5ecd1040640421c45
src="$root/target/ime-source"
if ! test -d "$src/.git"; then
  git init -q "$src"
  git -C "$src" fetch --depth 1 https://github.com/akaza-im/akaza.git "$rev"
  git -C "$src" checkout --detach FETCH_HEAD
fi
test "$(git -C "$src" rev-parse HEAD)" = "$rev"
cp "$src/romkan/default.json" romaji.json
cp "$src/LICENSE" AKAZA-LICENSE
mkdir -p "$src/libakaza/examples"
cp "$root/crates/nihime-ime/tools/akaza.rs" "$src/libakaza/examples/nihime_worker.rs"
sed -i '' 's/^version = "2026\.1226\.1"$/version = "2026.1229.0"/' "$src/Cargo.lock"
CARGO_PROFILE_RELEASE_DEBUG=0 cargo +stable build --locked -j 2 --manifest-path "$src/Cargo.toml" --release -p libakaza --example nihime_worker
cp "$src/target/release/examples/nihime_worker" akaza-worker
az=6da817432df43103904332a237a424a1ff015d14
fetch AZKNeuralBackend.h "https://raw.githubusercontent.com/azooKey/AzooKeyKanaKanjiConverter/$az/Sources/CZenzBackend/include/AZKNeuralBackend.h" 126750ec7c77bf0e9228c00dec9413d2460d2da273f4052b6644095a46e0e6fb
f="$dest/ZenzBackend.xcframework/macos-arm64_x86_64"
clang++ -std=c++17 -O2 -I. "$root/crates/nihime-ime/tools/zenz.cpp" -F"$f" -framework ZenzBackend -Wl,-rpath,"$f" -o zenz-worker.new
mv -f zenz-worker.new zenz-worker
echo "Run from Nihime with bash scripts/run-ime.sh"
