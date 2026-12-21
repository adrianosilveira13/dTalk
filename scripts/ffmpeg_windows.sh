#!/usr/bin/env bash
# Run from the unzipped source package on Linux with MinGW-w64 for Windows x86-64.
set -euo pipefail
# Accept the extracted FFmpeg-8.1.4-source folder or run from inside it.
cd "${1:-$(dirname "$0")}"
test -f src/ffmpeg-8.1.4.tar.xz
root=$PWD
jobs=${JOBS:-4}
export LC_ALL=C SOURCE_DATE_EPOCH=1796060900
export PKG_CONFIG_LIBDIR="$root/work/prefix/lib/pkgconfig"
unset PKG_CONFIG_PATH LIBRARY_PATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH
prefix="$root/work/prefix"
cross=x86_64-w64-mingw32-
mkdir -p work "$prefix/include" output/bin
if [ -e SHA256SUMS ]; then sha256sum -c SHA256SUMS; fi
if [ ! -d work/amf-headers-v1.5.3 ]; then
  for file in src/*.tar.xz src/*.tar.gz; do
    tar --no-same-owner -xf "$file" -C work
  done
fi
cd work
cp -R amf-headers-v1.5.3/AMF "$prefix/include/"
make -C nv-codec-headers-n12.2.72.0 PREFIX="$prefix" install
(
  cd x264-31e19f92f00c7003fa115047ce50978bc98c3a0d
  ./configure --host=x86_64-w64-mingw32 --cross-prefix="$cross" --prefix="$prefix" \
    --enable-static --disable-cli --disable-opencl --bit-depth=8 --chroma-format=420 \
    --extra-cflags="-ffile-prefix-map=$root=." --extra-ldflags="-static"
  make -j"$jobs"
  make install
)
cmake -S libvpl-2.17.0 -B vpl-build -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
  -DCMAKE_C_COMPILER="${cross}gcc" -DCMAKE_CXX_COMPILER="${cross}g++" -DCMAKE_RC_COMPILER="${cross}windres" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
  -DCMAKE_CXX_FLAGS="-ffile-prefix-map=$root=." -DCMAKE_C_FLAGS="-ffile-prefix-map=$root=." \
  -DBUILD_TESTS=OFF -DBUILD_SHARED_LIBS=OFF -DBUILD_EXAMPLES=OFF -DINSTALL_EXAMPLES=OFF
cmake --build vpl-build -j "$jobs"
cmake --install vpl-build
# Permit the C and C++ cross compilers to have separate library search paths.
cp "$("${cross}g++" -print-file-name=libstdc++.a)" "$prefix/lib/"
cd ffmpeg-8.1.4
./configure --target-os=mingw32 --arch=x86_64 --cross-prefix="$cross" \
  --pkg-config=pkg-config --pkg-config-flags=--static --enable-cross-compile \
  --extra-cflags=-I../prefix/include --extra-cxxflags=-I../prefix/include \
  --extra-ldflags="-static -L../prefix/lib" --extra-libs="-lstdc++ -lole32 -luuid -ladvapi32 -lcfgmgr32" \
  --disable-shared --enable-static --disable-debug --disable-doc --disable-programs --enable-ffmpeg \
  --disable-autodetect --disable-network --disable-everything --enable-gpl --enable-version3 \
  --enable-libx264 --enable-libvpl --enable-amf --enable-ffnvcodec --enable-nvenc \
  --enable-d3d11va --enable-w32threads --enable-protocol=pipe,file \
  --enable-indev=lavfi --enable-demuxer=flv,mov,matroska --enable-parser=h264,hevc,mpeg4video,vp8,vp9,aac,opus,vorbis \
  --enable-decoder=h264,rawvideo,wrapped_avframe,aac,vp8,vp9,opus,vorbis,hevc,mp3,mjpeg,mpeg4,pcm_s16le --enable-encoder=mjpeg,pcm_s16le,libx264,h264_amf,h264_qsv,h264_nvenc,rawvideo,wrapped_avframe \
  --enable-muxer=flv,rawvideo,null,mjpeg,pcm_s16le --enable-filter=aresample,gfxcapture,testsrc2,hwdownload,format,scale,null,fps,buffer,buffersink \
  --enable-bsf=h264_mp4toannexb,extract_extradata
for component in MOV_DEMUXER MATROSKA_DEMUXER MJPEG_MUXER MJPEG_ENCODER PCM_S16LE_MUXER PCM_S16LE_ENCODER AAC_DECODER OPUS_DECODER VP9_DECODER ARESAMPLE_FILTER GFXCAPTURE_FILTER LIBX264_ENCODER H264_AMF_ENCODER H264_NVENC_ENCODER H264_QSV_ENCODER H264_DECODER LAVFI_INDEV; do
  grep -q "^#define CONFIG_$component 1" config_components.h || { echo "Missing $component";exit 1; }
done
make -j"$jobs" ffmpeg.exe
cp ffmpeg.exe "$root/output/bin/"
cp COPYING.GPLv3 "$root/output/LICENSE"
cp "$root/README.txt" "$root/output/README.txt"
