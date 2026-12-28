#!/bin/sh
# Run a command against a working rjtd tree without altering the pinned lockfile.
# Example: scripts/with-local-rjtd.sh ../rjtd/rjtd cargo run --locked
set -eu
if [ "$#" -lt 2 ]; then
    echo "Usage: $0 <rjtd workspace> <command> [args...]" >&2
    exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd -P)
engine=$(cd "$1" && pwd -P)
shift
if [ ! -f "$engine/crates/rjtd-model/src/jtd_save/footnote.rs" ]; then
    echo "Expected the rjtd workspace with the extended JTD writer." >&2
    exit 2
fi
scratch=$(mktemp -d "${TMPDIR:-/tmp}/nihime-engine.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$root/target"}
export NIHIME_JTD_WRITER=1
mkdir -p "$scratch/.cargo" "$root/dist/local-rjtd"
for item in src assets scripts tests web packaging LICENSE; do
    ln -s "$root/$item" "$scratch/$item"
done
engine=$(printf '%s' "$engine" | sed 's/[\\"]/\\&/g')
ln -s "$root/dist/local-rjtd" "$scratch/dist"
cp "$root/Cargo.toml" "$root/Cargo.lock" "$root/build.rs" "$scratch/"
cp -R "$root/macos" "$scratch/macos"
cat >"$scratch/.cargo/config.toml" <<CONFIG
[patch."https://github.com/OpenJTD/rjtd.git"]
rjtd-core = {path = "$engine/crates/rjtd-core"}
rjtd-model = {path = "$engine/crates/rjtd-model"}
rjtd-export = {path = "$engine/crates/rjtd-export"}
CONFIG
cd "$scratch"
# Only the scratch copy of the lockfile should select these three local paths.
cargo tree --depth 0 -p nihime >/dev/null
"$@"
