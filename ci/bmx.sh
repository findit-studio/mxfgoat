#!/bin/bash
# Builds bmx's `mxf2raw` into a prefix: the reference library's reader
# the reader laws run (`tests/readers.rs`), at the commit the design names
# (MXF-STAGE1.md, "bmx": github.com/bbc/bmx at 278a902, v1.6.0). libMXF
# and libMXF++ are in its tree; uriparser is fetched and built with it,
# and expat is the system's. Linked statically, so that the program alone
# is cached. The policy minimum lets CMake 4 configure
# the version helper libMXF fetches, which asks for CMake 2.8.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <prefix>" >&2
  exit 1
fi
PREFIX="$1"

COMMIT="278a9027580ea5f4a27d5d5040d5dc208c6ef538"

# An explicit template: macOS's `mktemp -d` alone ignores TMPDIR.
work="$(mktemp -d "${TMPDIR:-/tmp}/mxfgoat-bmx.XXXXXX")"
trap 'rm -rf "$work"' EXIT

git -c advice.detachedHead=false clone --quiet https://github.com/bbc/bmx "$work/bmx"
git -C "$work/bmx" -c advice.detachedHead=false checkout --quiet "$COMMIT"
test "$(git -C "$work/bmx" rev-parse HEAD)" = "$COMMIT"

cmake -S "$work/bmx" -B "$work/build" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DBUILD_SHARED_LIBS=OFF \
  -DBMX_BUILD_URIPARSER_SOURCE=ON \
  -DBMX_BUILD_WITH_LIBCURL=OFF \
  -DBMX_BUILD_TESTING=OFF \
  -DBMX_BUILD_TOOLS=OFF

if [ "$(uname)" = "Darwin" ]; then
  jobs="$(sysctl -n hw.ncpu)"
else
  jobs="$(nproc)"
fi
cmake --build "$work/build" --target mxf2raw -j"$jobs"
mkdir -p "$PREFIX/bin"
cp "$work/build/apps/mxf2raw/mxf2raw" "$PREFIX/bin/"
# Run once the build is gone: the program must stand alone (static
# libraries), as the cache restores it.
rm -rf "$work"
"$PREFIX/bin/mxf2raw" --version
