#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export NIHIME_IME_DIR="$PWD/target/nihime-ime"
if ! test -x "$NIHIME_IME_DIR/akaza-worker"; then
  echo 'Run bash scripts/prepare-ime.sh first.' >&2
  exit 1
fi
exec cargo run --locked -- "$@"
