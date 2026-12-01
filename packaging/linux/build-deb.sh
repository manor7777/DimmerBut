#!/bin/sh
# Builds dimmerbut_<version>_amd64.deb from the release binary and the GNOME extension.
# Usage: packaging/linux/build-deb.sh <version> <path-to-dimmerbut-binary> <output-dir>
set -eu

version="${1:?version, e.g. 0.3.0}"
binary="${2:?path to the dimmerbut binary}"
out="${3:?output directory}"

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
uuid="dimmerbut@manor7777.github.io"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

ext="$stage/usr/share/gnome-shell/extensions/$uuid"
install -d "$stage/DEBIAN" "$stage/usr/bin" "$ext" "$stage/usr/share/dbus-1/services" \
    "$stage/usr/lib/udev/rules.d" "$stage/usr/lib/modules-load.d" "$stage/usr/share/doc/dimmerbut"

install -m 0755 "$binary" "$stage/usr/bin/dimmerbut"
cp -r "$root/gnome-extension/." "$ext/"
sed -i "s/\"version-name\": *\"[^\"]*\"/\"version-name\": \"$version\"/" "$ext/metadata.json"
glib-compile-schemas "$ext/schemas"
install -m 0644 "$here/io.github.manor7777.DimmerBut.service" "$stage/usr/share/dbus-1/services/"
install -m 0644 "$here/60-dimmerbut-i2c.rules" "$stage/usr/lib/udev/rules.d/"
install -m 0644 "$here/dimmerbut-modules.conf" "$stage/usr/lib/modules-load.d/dimmerbut.conf"
install -m 0755 "$here/postinst" "$stage/DEBIAN/postinst"
install -m 0644 "$root/README.md" "$stage/usr/share/doc/dimmerbut/README.md"

find "$stage" -type d -exec chmod 0755 {} +
find "$ext" -type f -exec chmod 0644 {} +

size="$(du -sk "$stage" | cut -f1)"
# Newest glibc symbol version the binary actually needs, so the dependency is exact rather than guessed.
glibc="$(objdump -T "$binary" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -1)"
glibc="${glibc:-2.35}"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: dimmerbut
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Depends: gnome-shell (>= 46), libc6 (>= $glibc)
Installed-Size: $size
Maintainer: manor7777 <manor7777@users.noreply.github.com>
Homepage: https://github.com/manor7777/DimmerBut
Description: Software dimming, monitor brightness and night mode for GNOME
 Dims the screen below its minimum brightness, controls monitor brightness
 (DDC/CI on external displays, the backlight on laptop panels), powers
 monitors off, and applies an f.lux-style night mode that follows the sun.
 Includes a GNOME Shell extension (top-bar flyout, hotkeys, settings) and a
 small background service.
CONTROL

mkdir -p "$out"
dpkg-deb --build --root-owner-group "$stage" "$out/dimmerbut_${version}_amd64.deb" >/dev/null
echo "$out/dimmerbut_${version}_amd64.deb"
