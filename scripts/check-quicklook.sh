#!/bin/sh
# Exercise the same C/Objective-C boundary and providers without registering
# any extension with Launch Services or changing the user's default handlers.
set -eu
cd "$(dirname "$0")/.."
: "${OPENJTD_SAMPLE:?Set OPENJTD_SAMPLE to a JTD with 1–32 pages}"
app=dist/Nihime.app
frameworks="$PWD/$app/Contents/Frameworks"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/openjtd-ql.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
codesign --verify --deep "$app"
xcrun --sdk macosx clang -mmacosx-version-min=12.0 -fblocks -fobjc-arc -DOPENJTD_CHECK=1 \
    -framework Foundation -framework ImageIO -framework CoreGraphics \
    -Wl,-rpath,"$frameworks" -L"$frameworks" -lopenjtd_quicklook macos/quicklook/Provider.m -o "$scratch/check"
"$scratch/check" "$OPENJTD_SAMPLE"
