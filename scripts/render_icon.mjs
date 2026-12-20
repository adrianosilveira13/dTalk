// Optional artwork build. Normal application builds use the checked-in PNG and ICO.
import {readFile, writeFile} from "node:fs/promises";
import {createRequire} from "node:module";
const sharp = createRequire(import.meta.url)("sharp");
const asset = extension => new URL("../assets/manga." + extension, import.meta.url);
const original = await readFile(asset("svg"));
// Oversample the vector contour for small tray and taskbar icons.
const render = size => sharp(original, {density: 576}).resize(size, size).ensureAlpha();
await writeFile(asset("png"), await render(256).png().toBuffer());

// Uncompressed BGRA icons work for both the NSIS installer and Windows resources.
// Each bitmap is bottom-up with a separate, DWORD-aligned transparency mask.
const sizes = [16, 24, 32, 48, 64, 128, 256];
const header = Buffer.alloc(6 + sizes.length * 16);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(sizes.length, 4);
const frames = [header];
let offset = header.length;
for (const [index, size] of sizes.entries()) {
  const pixels = await render(size).raw().toBuffer();
  const stride = Math.ceil(size / 32) * 4;
  const frame = Buffer.alloc(40 + pixels.length + stride * size);
  frame.writeUInt32LE(40, 0);
  frame.writeUInt32LE(size, 4);
  frame.writeUInt32LE(size * 2, 8);
  frame.writeUInt16LE(1, 12);
  frame.writeUInt16LE(32, 14);
  frame.writeUInt32LE(pixels.length, 20);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const src = 4 * ((size - y - 1) * size + x);
      const dst = 40 + 4 * (y * size + x);
      frame[dst] = pixels[src + 2];
      frame[dst + 1] = pixels[src + 1];
      frame[dst + 2] = pixels[src];
      frame[dst + 3] = pixels[src + 3];
      if (!pixels[src + 3]) {
        frame[40 + pixels.length + y * stride + (x >> 3)] |= 128 >> (x % 8);
      }
    }
  }
  const entry = 6 + 16 * index;
  header[entry] = header[entry + 1] = size % 256;
  header.writeUInt16LE(1, entry + 4);
  header.writeUInt16LE(32, entry + 6);
  header.writeUInt32LE(frame.length, entry + 8);
  header.writeUInt32LE(offset, entry + 12);
  frames.push(frame);
  offset += frame.length;
}
await writeFile(asset("ico"), Buffer.concat(frames));
