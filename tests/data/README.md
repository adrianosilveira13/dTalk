# Local video fixture

`chat.mp4` is a five-second synthetic color test with a low-volume tone. It contains no user media or network references. The desktop harness sends these bytes through the normal attachment path on loopback. It checks the 120-frame preview, seeking, pause, audio toggle, resizing, rewind and close. The library test also checks corrupt input and cancellation.

Regenerate from the repository root using a full local FFmpeg build with libx264, AAC and the two test sources.

```sh
ffmpeg -f lavfi -i 'testsrc=size=240x136:rate=12:duration=5' \
  -f lavfi -i 'sine=frequency=330:duration=5' -af 'volume=0.08' \
  -c:v libx264 -threads:v 1 -preset medium -pix_fmt yuv420p -crf 26 \
  -movflags +faststart -c:a aac -b:a 32k -metadata creation_time=0 tests/data/chat.mp4
cargo test --locked --lib media::video::preview -- --include-ignored
```
