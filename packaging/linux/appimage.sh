#!/usr/bin/env bash
# Builds dist/NexRGB-<version>-linux-x86_64.AppImage. Only needs Docker: it compiles in a Debian 12,
# so the result does not depend on this computer's glibc.
set -euo pipefail
cd "$(dirname "$0")/../.."

if [[ ${NEXRGB_CAIXA:-} != 1 ]]; then
  mkdir -p target dist
  image=nexrgb-appimage
  docker build -q -t $image - < packaging/linux/Dockerfile
  exec docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/projeto" -w /projeto \
    -e NEXRGB_CAIXA=1 -e HOME=/tmp -e CARGO_HOME=/projeto/target/appimage/cargo \
    ${CARGO_BUILD_JOBS:+-e CARGO_BUILD_JOBS="$CARGO_BUILD_JOBS"} \
    $image packaging/linux/appimage.sh
fi

source packaging/comum.sh
openrgb=$(baixar "$OPENRGB_URL" "$OPENRGB_LINUX" "$OPENRGB_LINUX_SHA256")
tool=$(baixar "$APPIMAGETOOL_URL" "$APPIMAGETOOL" "$APPIMAGETOOL_SHA256")
runtime=$(baixar "$APPIMAGE_RUNTIME_URL" "$APPIMAGE_RUNTIME" "$APPIMAGE_RUNTIME_SHA256")
chmod +x "$openrgb" "$tool"

cargo build --release --locked --target-dir target/appimage

work=target/appimage/pacote
dir=$work/NexRGB.AppDir
rm -rf "$work"
mkdir -p "$dir"/usr/{bin,lib/nexrgb,share/applications,share/icons/hicolor/256x256/apps,share/doc/nexrgb}
cp target/appimage/release/nexrgb "$dir/usr/bin/nexrgb"
cp packaging/licencas/* "$dir/usr/share/doc/nexrgb/"
cp packaging/linux/nexrgb.desktop "$dir/usr/share/applications/"
cp packaging/nexrgb.png "$dir/usr/share/icons/hicolor/256x256/apps/"
cp packaging/linux/nexrgb.desktop packaging/nexrgb.png "$dir/"
ln -s nexrgb.png "$dir/.DirIcon"
# No script in between: NexRGB itself must be the process that gets launched.
ln -s usr/bin/nexrgb "$dir/AppRun"

(cd "$work" && "$OLDPWD/$openrgb" --appimage-extract >/dev/null)
mv "$work/squashfs-root/usr" "$dir/usr/lib/nexrgb/openrgb"
for lib in libusb-1.0.so.0 libOpenGL.so.0 libharfbuzz.so.0; do
  cp -L "/usr/lib/x86_64-linux-gnu/$lib" "$dir/usr/lib/nexrgb/openrgb/lib/"
  # Like the other libraries that ship with it: looks for its dependencies in its own folder.
  # shellcheck disable=SC2016
  patchelf --set-rpath '$ORIGIN' "$dir/usr/lib/nexrgb/openrgb/lib/$lib"
done
test -x "$dir/usr/lib/nexrgb/openrgb/bin/OpenRGB" # testar.sh is what checks that it opens

out=dist/NexRGB-$version-linux-x86_64.AppImage
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream --runtime-file "$runtime" "$dir" "$out"
echo "Pronto: $out"
