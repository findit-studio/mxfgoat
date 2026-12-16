#!/bin/bash
# Builds the pinned FFmpeg into a prefix: the `ffmpeg` and `ffprobe`
# programs the reader laws run (`tests/readers.rs`). They need FFmpeg's
# own components alone: the `dnxhd` encoder and decoder, PCM, the MXF
# demuxer and the raw `dnxhd` muxer, and the `lavfi` sources and filters
# that make the test content.
#
# Neither program is linked. The design's readings are FFmpeg 9.0.2's
# (MXF-STAGE1.md, "FFmpeg"); Homebrew's unversioned `ffmpeg` moves with
# every release, so CI builds the release tarball itself, pinned by
# version and checksum, and caches the result (`.github/actions/ffmpeg`).
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <prefix>" >&2
  exit 1
fi
PREFIX="$1"

VERSION="9.0.2"
# The release tarball's SHA-256, as Homebrew's `ffmpeg` 9.0.2 formula
# records it.
SHA256="8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e"

# An explicit template: macOS's `mktemp -d` alone ignores TMPDIR.
work="$(mktemp -d "${TMPDIR:-/tmp}/mxfgoat-ffmpeg.XXXXXX")"
trap 'rm -rf "$work"' EXIT

curl -fsSL --retry 3 "https://ffmpeg.org/releases/ffmpeg-${VERSION}.tar.xz" -o "$work/ffmpeg.tar.xz"
echo "${SHA256}  $work/ffmpeg.tar.xz" | shasum -a 256 -c -
tar -xJf "$work/ffmpeg.tar.xz" -C "$work"
cd "$work/ffmpeg-${VERSION}"

./configure \
  --prefix="$PREFIX" \
  --disable-shared \
  --enable-static \
  --disable-autodetect \
  --enable-pthreads \
  --disable-doc \
  --disable-debug \
  --disable-ffplay

if [ "$(uname)" = "Darwin" ]; then
  jobs="$(sysctl -n hw.ncpu)"
else
  jobs="$(nproc)"
fi
make -j"$jobs"
make install
