#!/bin/bash
# Build a small, standalone LGPL FFmpeg for Manga's existing FLV pipes.
set -euo pipefail
export MACOSX_DEPLOYMENT_TARGET=14.0
cd "$(dirname "$0")/.."
mkdir -p target
cd target
version=9.1
archive="ffmpeg-$version.tar.xz"
if [[ ! -f "$archive" ]]; then
    curl --fail --location --retry 3 "https://ffmpeg.org/releases/$archive" -o "$archive.part"
    mv "$archive.part" "$archive"
fi
echo "1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433  $archive" | shasum -a 256 -c -
tar xf "$archive"
cd "ffmpeg-$version"
./configure --disable-autodetect --disable-everything --disable-doc --disable-debug \
    --disable-ffplay --disable-ffprobe --disable-network --enable-videotoolbox \
    --enable-protocol=pipe --enable-muxer=rawvideo,flv --enable-demuxer=rawvideo,flv \
    --enable-encoder=rawvideo,h264_videotoolbox --enable-decoder=rawvideo,h264,wrapped_avframe \
    --enable-parser=h264 --enable-indev=lavfi --enable-filter=testsrc2,scale,format,fps
make -j4 ffmpeg
./ffmpeg -hide_banner -encoders | grep h264_videotoolbox
