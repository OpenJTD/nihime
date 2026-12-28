#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
target_dir=${CARGO_TARGET_DIR:-target}
cargo build --locked --release --target-dir "$target_dir" -p nihime -p openjtd-quicklook
# File providers may add FinderInfo to bundles in Documents. Sign and archive
# the clean bundle in local temporary storage before copying it into dist.
scratch=$(mktemp -d "${TMPDIR:-/tmp}/openjtd-macos.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
app="$scratch/Nihime.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp -X macos/Info.plist "$app/Contents/"
cp -X assets/AppIcon.icns LICENSE assets/*OFL.txt "$app/Contents/Resources/"
python3 scripts/notices.py "$(rustc -vV | sed -n 's/^host: //p')" > "$app/Contents/Resources/THIRD_PARTY_NOTICES.txt"
for strings in macos/*.lproj/InfoPlist.strings; do
    locale_dir=$(basename "$(dirname "$strings")")
    mkdir -p "$app/Contents/Resources/$locale_dir"
    plutil -lint "$strings"
    cp -X "$strings" "$app/Contents/Resources/$locale_dir/"
done
install -m 755 "$target_dir/release/nihime" "$app/Contents/MacOS/Nihime"
scripts/bundle-quicklook.sh "$app" "$target_dir"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --deep "$app"
mkdir -p dist
ditto -c -k --keepParent --norsrc "$app" "$scratch/Nihime-macOS.zip"
mv "$scratch/Nihime-macOS.zip" dist/
ditto --norsrc "$app" dist/Nihime.app
codesign --verify dist/Nihime.app
echo "Built dist/Nihime.app and dist/Nihime-macOS.zip"
