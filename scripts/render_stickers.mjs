// Optional artwork build, using the same sharp installation as render_icon.mjs.
import {readFile, writeFile} from "node:fs/promises";
import {createRequire} from "node:module";
const sharp = createRequire(import.meta.url)("sharp");
const path = ext => new URL("../assets/stickers." + ext, import.meta.url);
const svg = await readFile(path("svg"));
const png = await sharp(svg, {density: 288}).resize(1024,512)
    .ensureAlpha().png({compressionLevel: 9}).toBuffer();
await writeFile(path("png"), png);
