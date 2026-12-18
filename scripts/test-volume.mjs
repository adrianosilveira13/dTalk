// Run beside playwright-core on Windows. Needs about 300 MiB of temporary disk space.
import {chromium} from "playwright-core";
import assert from "node:assert/strict";
import {mkdtemp, open, rm, stat} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {example} from "../docs/pt-BR/guide/exemplo.mjs";

const origin = "http://127.0.0.1:" + (process.argv.includes("--instalado") ? "47683" : "47684");
const rows = 8640;
const base = example().map(({build, report}) => {
  const period = report.samples;
  const end = period.at(-1).totals;
  const samples = Array.from({length:rows}, (_,i) => {
    const sample = period[i % period.length], past = Math.floor(i / period.length);
    const totals = Object.fromEntries(Object.keys(end).map(key =>
      [key, sample.totals[key] + past * end[key]]));
    return {...sample, elapsed_ms: (i+1) * 10000, totals};
  });
  return {build, report: {...report, samples}};
});

async function exportBatch(dir, from, count) {
  const path = join(dir, "batch-" + from + ".json");
  const file = await open(path, "wx");
  try {
    await file.writeFile("[");
    for (let i = from; i < from + count; i++) {
      const item = base[i % base.length];
      const run = "r" + String(i).padStart(16, "0");
      const row = JSON.stringify({...item, report: {...item.report, run}});
      await file.writeFile((i === from ? "" : ",") + row);
    }
    await file.writeFile("]");
    return path;
  } finally {
    await file.close();
  }
}

const dir = await mkdtemp(join(tmpdir(), "Manga-volume-"));
let browser;
try {
  const full = await exportBatch(dir, 0, 30);
  const more = await exportBatch(dir, 30, 5);
  const bytes = (await stat(full)).size;
  assert.ok(bytes <= 256 * 1024 * 1024);
  browser = await chromium.launch({channel:"msedge", headless:true,
    args:["--no-first-run", "--disable-background-networking", "--disable-sync"]});
  const page = await browser.newPage();
  page.setDefaultTimeout(60000);
  const failures = [];
  page.on("pageerror", err => failures.push(err.message));
  const response = await page.goto(origin + "/metricas");
  assert.equal(response.status(), 200);
  // Edge requests the local tab icon after the initial load event.
  await page.waitForLoadState("networkidle");
  page.on("request", req => {
    const url = new URL(req.url());
    failures.push(url.origin === origin ? url.pathname : "External request");
  });
  const $ = selector => page.locator(selector);
  const started = Date.now();
  await $("#files").setInputFiles(full);
  await $("#origin").getByText(/30 registros/).waitFor();
  console.log("Import", 30*rows, "samples", bytes, "bytes", Date.now()-started, "ms");
  assert.equal(await $("#which option").count(), 30);
  assert.equal(await $("#demoNote").isVisible(), false);
  await $("#which").selectOption({index:29});
  assert.equal(await $("#cursor").getAttribute("max"), String(rows - 1));
  await $("#cursor").press("End");
  assert.equal(await $("#cursor").inputValue(), String(rows - 1));
  assert.match(await $("#reading").textContent(), /24:00:00/);
  await $("#mode").selectOption("community");
  assert.equal(await $("#which option").count(), 10);
  const id = await $("#which").inputValue();
  await $("#files").setInputFiles(more);
  await $("#status").getByText(/Limite de 300 mil/).waitFor();
  assert.equal(await $("#which").inputValue(), id);
  await $("#mode").selectOption("");
  assert.equal(await $("#which option").count(), 30);
  await $("#reset").click();
  assert.equal(await $("#which option").count(), 0);
  assert.deepEqual(failures, []);
  console.log("Playback, filtering, overflow rejection and reset OK");
} finally {
  try {
    await browser?.close();
  } finally {
    await rm(dir, {recursive:true, force:true, maxRetries:3});
  }
}
