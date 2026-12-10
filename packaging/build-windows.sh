#!/bin/sh
# Builds the gate's Windows downloads from an already-compiled release exe:
# an installer (Inno Setup) and a portable zip.
# Usage: packaging/build-windows.sh [target/release/maptorium-gps-gate.exe] [output-dir]
# Needs: Git Bash on Windows, 7z (7-Zip) and Inno Setup 6 (ISCC.exe).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
exe=maptorium-gps-gate.exe
bin=${1:-"$root/target/release/$exe"}
outdir=${2:-"$root/dist"}

if [ ! -f "$bin" ]; then
    echo "error: binary not found: $bin" >&2
    echo "hint: run 'cargo build --release' first" >&2
    exit 1
fi
command -v 7z >/dev/null 2>&1 || {
    echo "error: 7z not found (https://www.7-zip.org)" >&2
    exit 1
}
iscc=$(command -v iscc 2>/dev/null || echo "/c/Program Files (x86)/Inno Setup 6/ISCC.exe")
[ -f "$iscc" ] || {
    echo "error: Inno Setup's ISCC.exe not found (https://jrsoftware.org/isinfo.php)" >&2
    exit 1
}
# Git Bash would turn /-arguments into paths under its own folder; the
# Windows programs here take them as they are.
export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*'

version=$(grep -m1 '^version' "$root/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')
mkdir -p "$outdir"
outdir=$(cd "$outdir" && pwd)
workdir=$(mktemp -d)
trap 'rm -rf "$workdir"' EXIT INT TERM
folder="maptorium-gps-gate-${version}-windows-x86_64"
mkdir "$workdir/$folder"
cp "$bin" "$workdir/$folder/$exe"
for f in README.md LICENSE-MIT LICENSE-APACHE; do
    cp "$root/$f" "$workdir/$folder/$f"
done

"$iscc" -Q "-DVersion=$version" "-DSource=$(cygpath -w "$workdir/$folder")" \
    "-DOutputName=$folder-setup" "-DOutputDir=$(cygpath -w "$outdir")" \
    "$(cygpath -w "$here/windows/maptorium-gps-gate.iss")"
echo "Built $outdir/$folder-setup.exe"

zip="$outdir/$folder-portable.zip"
rm -f "$zip"
# 7z is a Windows program: give it the Windows path.
(cd "$workdir" && 7z a -tzip -bso0 "$(cygpath -w "$zip")" "$folder")
[ -f "$zip" ] || { echo "error: 7z did not write $zip" >&2; exit 1; }
echo "Built $zip"
