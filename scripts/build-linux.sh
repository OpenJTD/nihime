#!/bin/sh
# Stage a portable tree for a user's chosen prefix. Do not install or register it.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] || { echo "Build this archive on Linux." >&2; exit 1; }
target=${CARGO_TARGET_DIR:-target}
cargo build --release --locked --target-dir "$target"
work=$(mktemp -d "${TMPDIR:-/tmp}/openjtd-linux.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
name=org.openjtd.viewer
mkdir -p "$work/bin" "$work/share/applications" "$work/share/mime/packages" \
    "$work/share/icons/hicolor/scalable/apps" "$work/share/doc/nihime" dist
install -m 755 "$target/release/nihime" "$work/bin/nihime"
install -m 644 "packaging/linux/$name.desktop" "$work/share/applications/"
install -m 644 "packaging/linux/$name.xml" "$work/share/mime/packages/"
install -m 644 assets/mark.svg "$work/share/icons/hicolor/scalable/apps/$name.svg"
install -m 644 LICENSE assets/*OFL.txt "$work/share/doc/nihime/"
python3 scripts/notices.py "$(rustc -vV | sed -n 's/^host: //p')" > "$work/share/doc/nihime/THIRD_PARTY_NOTICES.txt"
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$work/share/applications/$name.desktop"
fi
tar -czf "dist/Nihime-Linux-$(uname -m).tar.gz" -C "$work" bin share
