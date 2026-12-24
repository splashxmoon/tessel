#!/bin/sh
# Runs a command with the exact geometry engine (OpenCASCADE) at hand:
#
#   dev/exact.sh cargo test --features exact
#
# The first run fetches OpenCASCADE's own source at a pinned version, checks it
# against the hash below and builds it, which takes about ten minutes and needs
# cmake. The result is kept in one place for every copy of this repository.
set -eu

version=8_0_2
# The same value Homebrew and conda-forge publish for this release.
sha=4b3ecaa559cd4f772a8a763668ca692bf79a36b05c41e8871139eb8d4625de9c
url=https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/V$version.tar.gz

here=$(cd "$(dirname "$0")/.." && pwd)
cache=${TESSEL_ENGINE:-$HOME/.cache/tessel}
target=$(rustc -vV | sed -n 's/^host: //p' | tr - _)
root=$cache/occt-$version
source=$cache/occt-V$version.tar.gz
# cadrum writes this file last, when its build of OpenCASCADE is whole.
ready=$root/occt-${version}_rev0-$target

checked() { echo "$sha  $1" | shasum -a 256 -c - >/dev/null 2>&1; }

mkdir -p "$cache"
export OCCT_ROOT="$root" CADRUM_SOURCE_URL="file://$source"
if [ ! -e "$ready" ]; then
  command -v cmake >/dev/null || { echo "Building OpenCASCADE needs cmake, which is not installed." >&2; exit 1; }
  if ! mkdir "$root.building" 2>/dev/null; then
    echo "Another build of OpenCASCADE is running. If not, remove $root.building" >&2
    exit 1
  fi
  trap 'rmdir "$root.building"' EXIT
  trap 'exit 1' INT TERM
  if [ ! -f "$source" ] || ! checked "$source"; then
    curl -fsSL -o "$source.new" "$url"
    checked "$source.new" || { echo "OpenCASCADE's source does not have the expected hash; not using it." >&2; exit 1; }
    mv "$source.new" "$source"
  fi
  # A build that was stopped half way is not worth keeping.
  rm -rf "$root"
  (cd "$here" && nice cargo build -j "${TESSEL_ENGINE_JOBS:-4}" --locked -p tessel --lib --features exact)
  [ -e "$ready" ] || { echo "OpenCASCADE did not build." >&2; exit 1; }
  rmdir "$root.building"
  trap - EXIT INT TERM
fi
exec "$@"
