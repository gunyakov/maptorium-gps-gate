#!/bin/sh
# Installs the program and its desktop files under a prefix: the binary,
# the menu entry and the icons. The deb and the rpm share it, so both ship
# the same files.
# Usage: packaging/install-files.sh <binary> <prefix>   (e.g. "$pkg/usr")
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
bin=$1
prefix=$2
name=maptorium-gps-gate

install -Dm755 "$bin" "$prefix/bin/$name"
install -Dm644 "$here/$name.desktop" "$prefix/share/applications/$name.desktop"
install -Dm644 "$root/assets/$name.svg" "$prefix/share/icons/hicolor/scalable/apps/$name.svg"
for n in 16 24 32 48 64 128 256; do
    install -Dm644 "$root/assets/png/$name-$n.png" "$prefix/share/icons/hicolor/${n}x${n}/apps/$name.png"
done
