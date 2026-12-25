#!/bin/bash
# Builds dist/Sanzhi.app. `./build.sh try` builds dist/try/Sanzhi.app, the same app with the tests inside.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
TRY=${1:-}
[ -f Resources/dict.tsv ] || python3 -I tools/build_dict.py
# The folder names of this Mac stay out of the app, and it also runs on macOS 15.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build" MACOSX_DEPLOYMENT_TARGET=15.0
cargo build --release -j 4 ${TRY:+--features try}

# This Mac's Command Line Tools have a duplicate module file that breaks Swift. Hide it for this build only.
W="$PWD/target/swift"; mkdir -p "$W"; : > "$W/empty.modulemap"
echo "{\"version\":0,\"case-sensitive\":\"false\",\"roots\":[{\"name\":\"/Library/Developer/CommandLineTools/usr/include/swift/module.modulemap\",\"type\":\"file\",\"external-contents\":\"$W/empty.modulemap\"}]}" > "$W/overlay.yaml"
if [ src/translate.swift -nt "$W/sanzhi-translate" ] || [ build.sh -nt "$W/sanzhi-translate" ]; then
  mkdir -p "$W/src" && cp src/translate.swift "$W/src/main.swift"
  swiftc -target arm64-apple-macos15.0 -swift-version 5 -Osize -vfsoverlay "$W/overlay.yaml" -Xcc -ivfsoverlay -Xcc "$W/overlay.yaml" -module-cache-path "$W/cache" "$W/src/main.swift" -o "$W/sanzhi-translate"
  strip -x "$W/sanzhi-translate"
fi

if [ ! -f assets/Sanzhi.icns ]; then
  T="$W/icon.iconset"; rm -rf "$T"; mkdir -p "$T"
  cargo run --release --features try --bin sanzhi -- --render "$W"
  cargo build --release -j 4 ${TRY:+--features try}
  for s in 16 32 128 256 512; do
    sips -z $s $s "$W/icon.png" --out "$T/icon_${s}x${s}.png" >/dev/null
    sips -z $((s*2)) $((s*2)) "$W/icon.png" --out "$T/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$T" -o assets/Sanzhi.icns
fi

D=dist${TRY:+/try}/Sanzhi.app; A=$D/Contents
rm -rf "$D"; mkdir -p "$A/MacOS" "$A/Resources"
cp target/release/sanzhi target/release/sanzhi-reader "$W/sanzhi-translate" "$A/MacOS/"
cp assets/Sanzhi.icns "$A/Resources/"
python3 -I tools/licences.py . aarch64-apple-darwin "$A/Resources/Licences.txt"
cat > "$A/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Sanzhi</string>
<key>CFBundleDisplayName</key><string>Sanzhi 三只</string>
<key>CFBundleIdentifier</key><string>local.sanzhi.app</string>
<key>CFBundleExecutable</key><string>sanzhi</string>
<key>CFBundleIconFile</key><string>Sanzhi</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>15.0</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
# `runtime`: no other program can put its code into Sanzhi and use the permission for Screen Recording.
sign() { codesign --force --options runtime --sign - "$@"; }
for f in sanzhi-reader sanzhi-translate; do sign --identifier "local.sanzhi.$f" "$A/MacOS/$f"; done
if [ -n "$TRY" ]; then
  # The permission stays after a rebuild. Any program could use this name, so this rule is only for the test app.
  sign --identifier local.sanzhi.app -r='designated => identifier "local.sanzhi.app"' "$D"
else
  sign --identifier local.sanzhi.app "$D"
fi
echo "Built $D ($(du -sh "$D" | cut -f1))"
