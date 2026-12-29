#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p target/ime-bench
cd target/ime-bench
rev=401666cd56d1a570c2021798b64b6da4396bfd45
hash=e9eb668fd6aa14b1e26436f429b5550108af0a1dfd443b8cea0bcb3ab3028fca
if ! test -f bench.json; then
  curl -fsSL --max-time 30 "https://raw.githubusercontent.com/azooKey/AJIMEE-Bench/$rev/JWTD_v2/v1/evaluation_items.json" -o bench.json.part
  echo "$hash  bench.json.part" | shasum -a 256 -c -
  mv bench.json.part bench.json
fi
echo "$hash  bench.json" | shasum -a 256 -c -
