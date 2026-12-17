import {merge, modes, groups, summarize, delivery} from "./analise.mjs";
import {timeline, duration} from "./grafico.mjs";
import {example} from "./exemplo.mjs";

const $ = id => document.getElementById(id);
const files = $("files"), drop = $("drop"), app = $("report");
const build = $("build"), mode = $("mode"), which = $("which");
let database = new Map(), selected = [], demo = false, busy = false;
const format = new Intl.NumberFormat("pt-BR", {maximumFractionDigits: 2});
const n = x => x == null ? "—" : format.format(x);
const pct = x => x == null ? "—" : n(x * 100) + "%";
const ms = x => x == null ? "—" : n(x) + " ms";
function bytes(x) {
  const index = Math.max(0, Math.min(4, Math.floor(Math.log2(Math.max(1, x)) / 10)));
  return n(x / 1024 ** index) + " " + ["B", "KiB", "MiB", "GiB", "TiB"][index];
}
function element(tag, content, className = "") {
  const value = document.createElement(tag);
  value.textContent = content;
  value.className = className;
  return value;
}
function card(name, value, context) {
  const panel = element("article", "", "panel");
  panel.append(element("p", name), element("strong", value), element("small", context));
  return panel;
}
function list(items) {
  const table = element("dl", "", "panel");
  for (const [name, value] of items) {
    const row = element("div", "");
    row.append(element("dt", name), element("dd", value));
    table.append(row);
  }
  return table;
}
function describe(d) {
  const t = d.totals;
  const calls = d.count === 1 ? "1 sessão" : n(d.count) + " sessões";
  $("range").textContent = calls + " · " + duration(d.elapsed) + " de coleta"
    + (d.partial ? " · início fora da janela de retenção" : "");
  $("summary").replaceChildren(
    card("Em voz com o grupo", duration(d.voiceTime), "Estimativa somada por sessão"),
    card("Maior p95 de latência", ms(d.maxRtt), "Ida e volta no pior intervalo"),
    card("Lacunas de voz", pct(d.gap), n(t.voice_gap) + " blocos ausentes estimados"),
    card("Upload evitado", d.savedShare == null ? "—" : bytes(t.video_avoided_bytes),
      d.savedShare == null ? "Sem vídeo transmitido" : pct(d.savedShare) + " na origem · estimativa")
  );
  $("details").replaceChildren(
    list([
      ["Pico de pessoas em voz", n(d.peakVoice)],
      ["Diretas por tempo de conexão", pct(d.directShare)],
      ["Mudanças para relay / para direta", n(t.path_to_relay) + " / " + n(t.path_to_direct)],
      ["Reconexões / mudanças de coordenação", n(t.reconnects) + " / " + n(t.handovers)],
      ["Maior tempo para detectar a saída", ms(d.maxHandover)],
      ["Maior variação da voz p95", ms(d.maxJitter)],
      ["Maior intervalo entre blocos de voz", ms(d.maxVoiceInterval)],
      ["Voz reordenada / reconstruída", n(t.voice_reordered) + " / " + n(t.voice_concealed)],
      ["Blocos atrasados ou repetidos", n(t.voice_late)],
      ["Perdas informadas pelo QUIC", pct(d.quicLoss)],
      ["Marcas de voz / vídeo / conexão", [d.marks.voice,d.marks.video,d.marks.connection].join(" / ")],
    ]),
    list([
      ["Enviado / recebido", bytes(t.up_bytes) + " / " + bytes(t.down_bytes)],
      ["Vídeo enviado na origem", bytes(t.video_source_bytes)],
      ["Vídeo repassado a outros", bytes(t.forwarded_bytes)],
      ["Quadros recebidos / decodificados", n(t.video_received) + " / " + n(t.video_displayed)],
      ["Maior trânsito do vídeo p95", ms(d.maxVideo)],
      ["Maior espera pela primeira imagem", ms(d.maxFirstFrame)],
      ["Maior intervalo entre imagens", ms(d.maxDecodeInterval)],
      ["Intervalos de vídeo acima de 500 ms", n(t.video_gaps)],
      ["Trocas após falha de repasse", n(t.video_fallbacks)],
      ["Descartes de fila", n(t.queue_dropped)],
      ["Pico de CPU / memória da janela",
        d.peakCpu == null ? "—" : n(d.peakCpu) + "% / " + n(d.peakMemory) + " MiB"],
    ])
  );
}
function table() {
  const header = element("thead", ""), body = element("tbody", "");
  const labels = ["Versão", "Política", "Sessões", "Em grupo", "Diretas", "Pior p95", "Lacunas de voz", "Upload evitado"];
  const titles = element("tr", "");
  for (const label of labels) titles.append(element("th", label));
  header.append(titles);
  for (const d of groups(selected)) {
    const values = [d.build, modes[d.mode], d.count, duration(d.voiceTime), pct(d.directShare),
      ms(d.maxRtt), pct(d.gap), d.savedShare == null ? "—" : bytes(d.totals.video_avoided_bytes)];
    const row = element("tr", "");
    for (const value of values) row.append(element("td", value));
    body.append(row);
  }
  $("comparison").replaceChildren(header,body);
}
function options(control, first, values, requested) {
  control.replaceChildren();
  if (first) control.add(new Option(first, ""));
  for (const [key,label] of values) control.add(new Option(label, key));
  if (values.some(([key]) => key === requested)) control.value = requested;
}
const runA = $("runA"), runB = $("runB");
function compare(changed) {
  if (runA.value === runB.value) {
    const other = changed === runB ? runA : runB;
    other.value = selected.find(r => r.id !== changed.value).id;
  }
  const a = database.get(runA.value), b = database.get(runB.value);
  const readings = [a,b].map(run => {
    const data = summarize([run]);
    return {...data, ...delivery(run), toRelay: data.totals.path_to_relay, toDirect: data.totals.path_to_direct};
  });
  const [x,y] = readings;
  const head = element("thead", ""), body = element("tbody", "");
  const titles = element("tr", "");
  for (const title of ["Indicador", "A", "B", "B − A"]) {
    const th = element("th", title);
    th.scope = "col";
    titles.append(th);
  }
  head.append(titles);
  const signed = d => (d > 0 ? "+" : "") + n(d);
  const diff = (left,right,percent) => left == null || right == null ? "—"
    : percent ? signed((right-left)*100) + " p.p." : signed(right-left);
  const rows = [
    ["Formatos observados", "formats", values => values.join(", ") || "—", false],
    ["Segundos transmitindo com público", "sourceMs", v => n(v / 1000), "seconds"],
    ["Espectadores em média", "audience", n],
    ["Tempo com repasse planejado", "helped", pct, "percent"],
    ["Upload de vídeo na origem (Mbps)", "uploadMbps", n],
    ["Upload na origem por espectador (Mbps)", "perViewerMbps", n],
    ["Quadros produzidos por segundo", "sendFps", n],
    ["Segundos assistindo", "viewerMs", v => n(v / 1000), "seconds"],
    ["Quadros decodificados por segundo", "viewFps", n],
    ["Lacunas de voz", "gap", pct, "percent"],
    ["Maior p95 de ida e volta (ms)", "maxRtt", n],
    ["Maior p95 de trânsito do vídeo (ms)", "maxVideo", n],
    ["Rotas diretas", "directShare", pct, "percent"],
    ["Maior espera pela primeira imagem (ms)", "maxFirstFrame", n],
    ["Maior intervalo entre imagens (ms)", "maxDecodeInterval", n],
    ["Maior intervalo entre blocos de voz (ms)", "maxVoiceInterval", n],
    ["Mudanças de rota direta para relay", "toRelay", n],
    ["Mudanças de relay para rota direta", "toDirect", n],
  ];
  for (const [name,field,format,kind] of rows) {
    const row = element("tr", ""), label = element("th", name);
    label.scope = "row";
    const delta = kind === false ? "—" : kind === "seconds"
      ? signed((y[field] - x[field])/1000) : diff(x[field], y[field], kind === "percent");
    row.append(label,element("td", format(x[field])),element("td", format(y[field])),element("td", delta));
    body.append(row);
  }
  $("pairTable").replaceChildren(head,body);
  const notes = [];
  if (x.formats.join() !== y.formats.join() || x.formats.length > 1)
    notes.push("Os formatos de vídeo variaram.");
  if (x.audience != null && y.audience != null && Math.abs(x.audience-y.audience) > 0.1)
    notes.push("As audiências diferem. Confira o upload por espectador.");
  if (x.partial || y.partial) notes.push("Uma sessão já ultrapassou o período de retenção.");
  if ([x,y].some(v => !v.sourceMs && !v.viewerMs))
    notes.push("Uma sessão não tem duas amostras seguidas de vídeo comparáveis.");
  $("pairNote").textContent = notes.join(" ");
}
function preparePair(indices) {
  const active = selected.length >= 2;
  $("pair").hidden = !active;
  if (!active) {
    runA.replaceChildren();
    runB.replaceChildren();
    $("pairTable").replaceChildren();
    $("pairNote").textContent = "";
    return;
  }
  const optionsByRun = selected.map(r => [r.id,
    "#" + indices.get(r.id) + " · " + r.id.slice(-6) + " · " + r.build + " · " + modes[r.mode] + " · " + duration(r.samples.at(-1).elapsed_ms)
  ]);
  options(runA, "", optionsByRun, runA.value);
  options(runB, "", optionsByRun, runB.value);
  compare(runA);
}
function showTimeline() {
  const run = database.get(which.value);
  timeline(run?.samples ?? []);
}
function render() {
  const all = [...database.values()];
  const oldId = which.value;
  const versions = [...new Set(all.map(s => s.build))];
  options(build, "Todas", versions.map(k => [k,k]), build.value);
  const subset = all.filter(run => !build.value || run.build === build.value);
  const policies = [...new Set(subset.map(s => s.mode))];
  options(mode, "Todas", policies.map(k => [k,modes[k]]), mode.value);
  selected = subset.filter(run => !mode.value || run.mode === mode.value);
  $("start").hidden = all.length > 0;
  app.hidden = !all.length;
  if (!all.length) {
    preparePair();
    options(which, "", [], "");
    timeline([]);
    for (const name of ["summary","details","comparison","range"]) $(name).replaceChildren();
    return;
  }
  $("origin").textContent = demo ? "Demonstração · dados fictícios" : "Arquivos locais · " + n(all.length) + " registros";
  $("more").textContent = demo ? "Abrir meus dados" : "Adicionar arquivos";
  $("demoNote").hidden = !demo;
  const indices = new Map(all.map((r,i) => [r.id,i+1]));
  options(which, "", selected.map(r => [r.id,
    "#" + indices.get(r.id) + " · " + r.id.slice(-6) + " · " + modes[r.mode] + " · " + duration(r.samples.at(-1).elapsed_ms)
  ]), oldId);
  preparePair(indices);
  describe(summarize(selected));
  table();
  showTimeline();
}
function reset() {
  files.value = "";
  database.clear();
  demo = false;
  $("status").textContent = "";
  render();
}
async function open(items) {
  if (!items.length || busy) return;
  busy = true;
  $("status").textContent = "Lendo arquivos neste computador…";
  const buttons = document.querySelectorAll("button, select");
  buttons.forEach(button => { button.disabled = true; });
  try {
    const batch = Array.from(items);
    if (batch.length > 100 || batch.reduce((total,file) => total + file.size,0) > 256 * 1024 * 1024)
      throw new Error("Abra até 100 arquivos e 256 MiB de cada vez.");
    let next = demo ? new Map() : database;
    for (const file of batch) {
      if (!/\.json$/i.test(file.name)) throw new Error("Escolha os arquivos JSON. O CSV é para planilhas.");
      let input;
      try {
        input = JSON.parse(await file.text());
      } catch {
        throw new Error("Não foi possível ler o JSON. Exporte novamente no Fluxo.");
      }
      next = merge(next, input);
    }
    if (demo) reset();
    database = next;
    demo = false;
    $("status").textContent = "";
    build.value = mode.value = "";
    render();
  } catch (error) {
    $("status").textContent = error.message;
  } finally {
    files.value = "";
    buttons.forEach(button => { button.disabled = false; });
    busy = false;
  }
}
function exportSummary() {
  const rows = ["build,policy,sessions,elapsed_ms,voice_group_ms_est,direct_share,rtt_window_max_p95_ms,voice_gap_ratio,video_source_bytes,video_avoided_bytes_est,forwarded_bytes,handovers,reconnects,marked_voice,marked_video,marked_connection,voice_reordered,voice_concealed,voice_late,first_frame_max_ms,decode_interval_max_ms,voice_interval_max_ms,path_to_relay,path_to_direct"];
  for (const d of groups(selected)) {
    const t = d.totals;
    rows.push([d.build,d.mode,d.count,d.elapsed,d.voiceTime,d.directShare,d.maxRtt,d.gap,
      t.video_source_bytes,t.video_avoided_bytes,t.forwarded_bytes,t.handovers,t.reconnects,
      d.marks.voice,d.marks.video,d.marks.connection,t.voice_reordered,t.voice_concealed,t.voice_late,d.maxFirstFrame,d.maxDecodeInterval,
      d.maxVoiceInterval,t.path_to_relay,t.path_to_direct].join(","));
  }
  const url = URL.createObjectURL(new Blob([rows.join("\r\n") + "\r\n"], {type:"text/csv;charset=utf-8"}));
  const a = document.createElement("a");
  a.download = demo ? "exemplo-ficticio.csv" : "fluxo-comparacao.csv";
  a.href = url;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
files.onchange = () => open(files.files);
document.querySelectorAll(".import").forEach(button => { button.onclick = () => files.click(); });
$("demo").onclick = () => {
  reset();
  database = merge(database, example());
  demo = true;
  render();
};
$("csv").onclick = exportSummary;
$("reset").onclick = reset;
runA.onchange = () => compare(runA);
runB.onchange = () => compare(runB);
$("swapRuns").onclick = () => {
  [runA.value, runB.value] = [runB.value, runA.value];
  compare(runA);
};
which.onchange = showTimeline;
mode.onchange = build.onchange = render;
window.addEventListener("dragover", e => e.preventDefault());
window.addEventListener("drop", e => e.preventDefault());
drop.addEventListener("dragover", () => drop.classList.add("over"));
drop.addEventListener("dragleave", () => drop.classList.remove("over"));
drop.addEventListener("drop", e => { drop.classList.remove("over"); open(e.dataTransfer.files); });
