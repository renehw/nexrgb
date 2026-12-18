#!/usr/bin/env bash
# Builds dist/NexRGB-<version>-macos-<arm64|intel>.dmg for this Mac's chip type.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $(uname) == Darwin ]] || { echo "Este pacote só pode ser feito em um Mac." >&2; exit 1; }
source packaging/comum.sh

if [[ $(uname -m) == arm64 ]]; then
  chip=arm64 zip=$OPENRGB_MACOS_ARM64 sum=$OPENRGB_MACOS_ARM64_SHA256
else
  chip=intel zip=$OPENRGB_MACOS_INTEL sum=$OPENRGB_MACOS_INTEL_SHA256
fi
openrgb=$(baixar "$OPENRGB_URL" "$zip" "$sum")

export MACOSX_DEPLOYMENT_TARGET=15.0
cargo build --release --locked

work=target/macos
app=$work/dmg/NexRGB.app
rm -rf "$work"
mkdir -p "$app"/Contents/{MacOS,Helpers,Resources/licencas} "$work/NexRGB.iconset" dist
cp target/release/nexrgb "$app/Contents/MacOS/NexRGB"
cp packaging/licencas/* "$app/Contents/Resources/licencas/"
sed "s/@VERSAO@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp -R packaging/macos/*.lproj "$app/Contents/Resources/"
plutil -lint "$app"/Contents/Resources/*.lproj/InfoPlist.strings
for s in 16 32 128 256 512; do
  sips -z $s $s packaging/nexrgb-1024.png --out "$work/NexRGB.iconset/icon_${s}x$s.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) packaging/nexrgb-1024.png --out "$work/NexRGB.iconset/icon_${s}x$s@2x.png" >/dev/null
done
iconutil -c icns "$work/NexRGB.iconset" -o "$app/Contents/Resources/NexRGB.icns"

# ditto preserves the frameworks' internal symlinks, which other extractors break.
ditto -x -k "$openrgb" "$app/Contents/Helpers"
helper=$app/Contents/Helpers/OpenRGB.app
chmod +x "$helper/Contents/MacOS/OpenRGB"

# Local signing, no Apple account: from the inside out, after everything is in place.
codesign --force --deep --sign - "$helper"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
"$helper/Contents/MacOS/OpenRGB" --version

ln -s /Applications "$work/dmg/Applications"
out=dist/NexRGB-$version-macos-$chip.dmg
rm -f "$out"
# hdiutil sometimes finds the volume still busy with the system.
for try in 1 2 3; do
  hdiutil create -volname NexRGB -srcfolder "$work/dmg" -fs HFS+ -format UDZO "$out" && break
  [[ $try != 3 ]] || exit 1
  sleep 5
done
hdiutil verify "$out"
echo "Pronto: $out"
