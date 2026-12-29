#!/bin/bash
# Run from this directory on Apple Silicon with Cargo, Xcode and Python 3.12.
set -euo pipefail
src="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/nihime-ime.XXXXXXXX")"
echo "Working directory (retained for inspection): $work"
cd "$work"
cp "$src"/{cases.txt,probe.rs,score.cpp,run.py,public.py,compile.sh} .
checkout() {
  git init -q "$1"
  git -C "$1" fetch -q --depth 1 "$2" "$3"
  git -C "$1" checkout -q --detach FETCH_HEAD
  test "$(git -C "$1" rev-parse HEAD)" = "$3"
}
fetch() {
  curl --fail --location --max-time 300 --output "$1" "$2"
  echo "$3  $1" | shasum -a 256 -c -
}
checkout akaza https://github.com/akaza-im/akaza.git a468d632981f3e973da296e5ecd1040640421c45
checkout az https://github.com/azooKey/AzooKeyKanaKanjiConverter.git 6da817432df43103904332a237a424a1ff015d14
fetch ak.tar.gz https://github.com/akaza-im/akaza/releases/download/v2026.1229.0/akaza-default-model.tar.gz 8a835ddcbb4b9182c31a744b17604a559718e938318b6d17b2dc56ffc768d176
fetch z.gguf https://huggingface.co/Miwa-Keita/zenz-v3.2-small-gguf/resolve/ef3e66e3665fe6a19598e6578e9b88a994b647fd/ggml-model-Q5_K_M.gguf 29c223d4c23327b80fd13ebb5ab2555057a46317997d5da391584ffbef0db673
fetch z.zip https://github.com/azooKey/AzooKeyKanaKanjiConverter/releases/download/zenz-backend-v4/ZenzBackend.xcframework.zip cb0b60fa6dd2ea8f8284dee3ece874a518691fe4adcb18af94f488e891a1d26a
fetch bench.json https://raw.githubusercontent.com/azooKey/AJIMEE-Bench/401666cd56d1a570c2021798b64b6da4396bfd45/JWTD_v2/v1/evaluation_items.json e9eb668fd6aa14b1e26436f429b5550108af0a1dfd443b8cea0bcb3ab3028fca
fetch SKK-JISYO.L https://raw.githubusercontent.com/skk-dev/dict/0a164e6b990c5eb5b59eb7d8789f08865dc2f644/SKK-JISYO.L c791f578d1b4040fce282db29bc22b2cc7ea46f83e269fab2e0fa779e2967e40
tar xzf ak.tar.gz
unzip -q z.zip 'ZenzBackend.xcframework/macos-*/*'
mkdir -p akaza/libakaza/examples
cp probe.rs akaza/libakaza/examples/
# The upstream lock still lists 2026.1226.1 for its own nine packages.
sed -i '' 's/^version = "2026.1226.1"$/version = "2026.1229.0"/' akaza/Cargo.lock
CARGO_PROFILE_RELEASE_DEBUG=0 cargo +stable build -j 2 --locked --manifest-path akaza/Cargo.toml --release -p libakaza --example probe
bash compile.sh
akaza/target/release/examples/probe < cases.txt > ak.tsv
python3 run.py
python3 public.py
