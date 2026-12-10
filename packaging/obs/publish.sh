#!/bin/sh
# Sends a version of the gate to its openSUSE Build Service package, which
# builds the rpms and publishes them in its repositories. Makes the two
# source tarballs (the project at <ref>, and its crates from cargo vendor,
# since OBS builds offline), puts them with the spec into an osc checkout
# and commits it. The tarballs are reproducible, so sending the same ref
# twice changes nothing.
# Usage: packaging/obs/publish.sh <osc checkout of the package> [git ref, default HEAD]
#   e.g. osc checkout home:GoodZon:maptorium maptorium-gps-gate   (once)
#        packaging/obs/publish.sh home:GoodZon:maptorium/maptorium-gps-gate v0.1.0
# Needs: git, cargo, xz, osc logged in to the project.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
checkout=$(cd "$1" && pwd)
ref=${2:-HEAD}
package=maptorium-gps-gate

version=$(git -C "$root" show "$ref:Cargo.toml" | grep -m1 '^version' | sed 's/.*"\(.*\)".*/\1/')
name=$package-$version
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

git -C "$root" archive --format=tar --prefix="$name/" "$ref" > "$work/src.tar"
tar -x -C "$work" -f "$work/src.tar"
# The config cargo vendor prints points cargo at vendor/ (--quiet would
# drop it, and the build would try to go online).
(cd "$work/$name" && cargo vendor --locked --versioned-dirs vendor > cargo-config.toml)
grep -q vendored-sources "$work/$name/cargo-config.toml" || {
    echo "error: cargo vendor printed no source config" >&2
    exit 1
}

rm -f "$checkout/$package"-*.tar.xz
xz -T1 -6 < "$work/src.tar" > "$checkout/$name.tar.xz"
# Modes fixed too: cargo vendor writes under the umask, which differs
# between machines.
tar -c -C "$work" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    --mode=u+rwX,go+rX,go-w "$name/vendor" "$name/cargo-config.toml" | xz -T1 -6 > "$checkout/$name-vendor.tar.xz"
sed "s/^Version:.*/Version:        $version/" "$here/$package.spec" > "$checkout/$package.spec"

cd "$checkout"
osc addremove
osc commit -m "$package $version ($(git -C "$root" rev-parse --short "$ref"))"
