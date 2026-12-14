#!/bin/sh
# Builds a .deb from an already-compiled release binary.
# Usage: packaging/build-deb.sh [target/release/maptorium-gps-gate] [output-dir]
# Needs: dpkg-deb and objdump (binutils). Version is read from Cargo.toml.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
package=maptorium-gps-gate
bin=${1:-"$root/target/release/$package"}
outdir=${2:-"$root/dist"}

if [ ! -x "$bin" ]; then
    echo "error: binary not found or not executable: $bin" >&2
    echo "hint: run 'cargo build --release' first" >&2
    exit 1
fi

version=$(grep -m1 '^version' "$root/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')
case "$(uname -m)" in
    x86_64) debarch=amd64 ;;
    aarch64|arm64) debarch=arm64 ;;
    *) echo "error: unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac
# The newest glibc symbol the binary uses: depends on the build machine.
glibc=$(objdump -T "$bin" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)

stagedir=$(mktemp -d)
trap 'rm -rf "$stagedir"' EXIT INT TERM
pkg="$stagedir/$package"
doc="$pkg/usr/share/doc/$package"

sh "$here/install-files.sh" "$bin" "$pkg/usr"
for f in README.md LICENSE-MIT LICENSE-APACHE; do
    install -Dm644 "$root/$f" "$doc/$f"
done
cat > "$doc/copyright" <<COPYRIGHT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Source: https://github.com/gunyakov/maptorium-gps-gate

Files: *
Copyright: Gunyakov
License: MIT or Apache-2.0
 See LICENSE-MIT and LICENSE-APACHE in this directory. The Apache licence
 is also in /usr/share/common-licenses/Apache-2.0.
COPYRIGHT
chmod 644 "$doc/copyright"

# Pure Rust: the tray talks D-Bus itself, serial ports need no libudev and TLS is
# rustls; https sources with a real certificate check it against ca-certificates.
mkdir -p "$pkg/DEBIAN"
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: $package
Version: $version
Section: utils
Priority: optional
Architecture: $debarch
Maintainer: Gunyakov <web@gunyakov.pro>
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Homepage: https://github.com/gunyakov/maptorium-gps-gate
Depends: libc6 (>= $glibc), libgcc-s1
Recommends: ca-certificates
Description: NMEA splitter for Maptorium with a tray status icon
 Reads NMEA from one source (a serial GPS, found automatically, a TCP
 server, UDP or a log file) and hands it to many programs at once: a TCP
 server for Maptorium, UDP, serial ports, a virtual serial port for
 programs that only read serial ports, and a log file. The tray icon is
 green while NMEA arrives and red when it stops. Settings are changed
 through a small HTTP API.
CONTROL

mkdir -p "$outdir"
deb="$outdir/${package}_${version}_${debarch}.deb"
dpkg-deb -Zxz --root-owner-group --build "$pkg" "$deb" >/dev/null
echo "Built $deb"
