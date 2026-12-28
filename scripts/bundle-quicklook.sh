#!/bin/sh
set -eu
app=$1
target_dir=$2
frameworks="$app/Contents/Frameworks"
lib=libopenjtd_quicklook.dylib
install -m 755 "$target_dir/release/$lib" "$frameworks/$lib"
install_name_tool -id "@rpath/$lib" "$frameworks/$lib"
codesign --force --sign - --timestamp=none "$frameworks/$lib"
for kind in Preview Thumbnail; do
    name="Nihime$kind"
    ext="$app/Contents/PlugIns/$name.appex"
    mkdir -p "$ext/Contents/MacOS"
    cp -X "macos/quicklook/$kind.plist" "$ext/Contents/Info.plist"
    plutil -lint "$ext/Contents/Info.plist"
    if [ "$kind" = Thumbnail ]; then thumb=1; else thumb=0; fi
    xcrun --sdk macosx clang -mmacosx-version-min=12.0 -fblocks -fobjc-arc -fapplication-extension \
        -DOPENJTD_THUMBNAIL=$thumb -Os -Wl,-e,_NSExtensionMain \
        -Wl,-rpath,@executable_path/../../../../Frameworks \
        -framework Foundation -framework Quartz -framework UniformTypeIdentifiers \
        -framework QuickLookThumbnailing -framework ImageIO -framework CoreGraphics \
        -L"$frameworks" -lopenjtd_quicklook macos/quicklook/Provider.m -o "$ext/Contents/MacOS/$name"
    codesign --force --sign - --timestamp=none --entitlements macos/quicklook/Extension.entitlements "$ext"
    codesign --verify --strict "$ext"
done
