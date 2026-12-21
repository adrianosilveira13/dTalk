#!/bin/bash
# Build a standalone FFmpeg for screen sharing and local attachment previews.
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
    --enable-protocol=pipe --enable-muxer=rawvideo,flv,mjpeg,pcm_s16le --enable-demuxer=rawvideo,flv,mov,matroska \
    --enable-encoder=rawvideo,h264_videotoolbox,mjpeg,pcm_s16le --enable-decoder=rawvideo,h264,wrapped_avframe,aac,vp8,vp9,opus,vorbis,hevc,mp3,mjpeg,mpeg4,pcm_s16le \
    --enable-parser=h264,hevc,mpeg4video,vp8,vp9,aac,opus,vorbis --enable-indev=lavfi --enable-filter=testsrc2,scale,format,fps,aresample
make -j4 ffmpeg
./ffmpeg -hide_banner -encoders | grep h264_videotoolbox
