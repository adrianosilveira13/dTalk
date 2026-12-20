import {interval, issues} from "./analise.mjs";

const $ = id => document.getElementById(id);
const plot = $("plot"), cursor = $("cursor"), select = $("metric");
const colors = ["lilac", "green", "pink"];
let encoder = new Intl.NumberFormat("pt-BR", {maximumFractionDigits: 2});
let tr = text => text;
const value = n => n == null ? "—" : encoder.format(n);
const series = [
  ["Latência", "ms", ["Ida e volta p95", "Ida e volta p50"],
    s => [s.rtt_p95_ms, s.rtt_p50_ms],
    "Cada ponto resume o tempo de ida e volta dos pares naquele intervalo. Uma lacuna significa que não houve medição."],
  ["Vídeo", "FPS", ["Decodificado", "Enviado"],
    s => [s.gauges.fps_in, s.gauges.fps_out],
    "Um zero também pode indicar que não havia transmissão ativa para receber ou enviar."],
  ["Tráfego", "Mbps", ["Upload", "Download"],
    (_, d) => [d.upload, d.download],
    "Taxa média do tráfego do protocolo em cada intervalo, incluindo repasse e controle. Não inclui os cabeçalhos do transporte."],
  ["Rotas", "links", ["Diretas", "Relay"],
    s => [s.gauges.direct, s.gauges.relay],
    "Contagem de conexões com rota conhecida no fim da amostra. As conexões em negociação ficam de fora."],
  ["Voz", "%", ["Lacunas de voz"],
    (_, d) => [d.voiceGap == null ? null : d.voiceGap * 100],
    "Percentual de blocos de voz ausentes estimado pelas sequências recebidas. Trechos sem áudio ficam em branco."],
  ["Variação e trânsito", "ms", ["Variação da voz p95", "Trânsito do vídeo p95"],
    s => [s.jitter_p95_ms, s.video_transit_p95_ms],
    "A estimativa do vídeo usa a diferença entre relógios e termina antes da decodificação."],
  ["CPU", "%", ["CPU da janela"],
    s => [s.gauges.memory_mib ? s.gauges.cpu_permille / 10 : null],
    "O processo do FFmpeg e outros programas ficam fora desta leitura."],
  ["Memória", "MiB", ["Memória da janela"],
    s => [s.gauges.memory_mib || null],
    "Memória residente do processo da janela no final da amostra."],
  ["Decodificação", "ms", ["Espera pela primeira imagem", "Maior intervalo entre imagens"],
    s => [s.first_frame_max_ms ?? null, s.decode_interval_max_ms ?? null],
    "Máximos por amostra no espectador. A espera começa ao acompanhar uma transmissão nova. Intervalos contam quando a imagem seguinte fica pronta no mesmo vídeo. Um traço indica ausência de medida."],
  ["Intervalos de voz", "ms", ["Maior intervalo entre blocos"],
    s => [s.voice_interval_max_ms ?? null],
    "Maior espera entre dois blocos de voz decodificados da mesma pessoa com o microfone ativo. Inclui pausas na origem. Não mede a saída no fone."],
  ["Mudanças de rota", "trocas", ["Direta para relay", "Relay para direta"],
    (_, d) => [d.toRelay, d.toDirect],
    "Trocas observadas em uma mesma conexão QUIC. A primeira rota observada e as reconexões ficam de fora."],
  ["Entrega de voz", "blocos", ["Reordenados", "Reconstruídos", "Atrasados ou repetidos"],
    (_, d) => [d.reordered, d.concealed, d.late],
    "Blocos de 10 ms por intervalo. Os reordenados chegaram a tempo. Os reconstruídos substituem lacunas. Alguns pacotes atrasados podem corresponder a lacunas já contadas."],
];

export function duration(ms) {
  const n = Math.floor(ms / 1000);
  const pad = v => String(v).padStart(2, "0");
  return (n >= 3600 ? pad(Math.floor(n / 3600)) + ":" : "") + pad(Math.floor(n % 3600 / 60)) + ":" + pad(n % 60);
}

function text(tag, content, className = "") {
  const element = document.createElement(tag);
  element.textContent = content;
  element.className = className;
  return element;
}

function shape(tag, props, content, parent = plot) {
  const elem = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [key, v] of Object.entries(props)) elem.setAttribute(key, v);
  if (content !== undefined) elem.textContent = content;
  parent.append(elem);
  return elem;
}

function ceiling(n) {
  if (n === 0) return 1;
  const power = 10 ** Math.floor(Math.log10(n));
  return Math.ceil(n / power * 2) * power / 2;
}

let rows = [], metric, x, y, indicator;
export function chartLanguage(translate, formatter) {
  tr = translate;
  encoder = formatter;
  const current = select.value || "0";
  select.replaceChildren(...series.map(([label], i) => new Option(tr(label), String(i))));
  select.value = current;
}
select.onchange = draw;
cursor.oninput = () => read(Number(cursor.value));

function read(index) {
  if (!rows.length || !indicator) return;
  const {s, v} = rows[index];
  cursor.value = index;
  const [, unit, names] = metric;
  const time = duration(s.elapsed_ms);
  indicator.replaceChildren();
  const axis = x(s.elapsed_ms);
  shape("line", {x1:axis, y1:22, x2:axis, y2:y(0), class:"cursor"}, undefined, indicator);
  const parts = [text("time", time)];
  for (const [i, label] of names.entries()) {
    if (v[i] != null) shape("circle", {cx:axis, cy:y(v[i]), r:5, class:"point " + colors[i]}, undefined, indicator);
    parts.push(text("span", tr(label) + "  " + value(v[i]) + (v[i] != null ? " " + tr(unit) : "")));
  }
  parts.push(text("span", tr("{} em voz", s.gauges.voice)));
  const video = s.gauges.video;
  if (video) {
    const role = {source:"Transmissão", viewer:"Assistindo", helper:"Repasse sem assistir"}[video.role];
    parts.push(text("span", tr(role) + " · " + video.height + "p" + video.target_fps));
    if (video.role === "source") {
      const audience = video.viewers === 1 ? tr("1 espectador") : tr("{} espectadores", video.viewers);
      const helpers = video.helpers === 1 ? tr("1 voluntário") : tr("{} voluntários", video.helpers);
      parts.push(text("span", audience + " · " + helpers));
    }
  }
  if (s.issue) parts.push(text("span", tr("Falha marcada") + " · " + tr(issues[s.issue]), "issue"));
  $("reading").replaceChildren(...parts);
  cursor.setAttribute("aria-valuetext", parts.map(p => p.textContent).join(", "));
}

function draw() {
  const width = plot.clientWidth, height = plot.clientHeight;
  if (!rows.length || !width || !height) return;
  metric = series[Number(select.value)];
  const [, unit, names, values, note] = metric;
  $("plotNote").textContent = tr(note);
  const labels = names.map((name,i) => text("span", tr(name) + " (" + tr(unit) + ")", colors[i]));
  const marked = rows.filter(r => r.s.issue);
  if (marked.length) labels.push(text("span", tr("Falha marcada"), "alert"));
  $("legend").replaceChildren(...labels);
  let highest = null;
  for (const row of rows) {
    row.v = values(row.s, row.d);
    for (const v of row.v) if (v !== null) highest = Math.max(highest ?? 0, v);
  }
  plot.replaceChildren();
  plot.setAttribute("viewBox", "0 0 " + width + " " + height);
  const max = ceiling(highest ?? 1);
  const left = 56, right = width - 20, bottom = height - 32;
  const from = rows[0].s.elapsed_ms, to = rows.at(-1).s.elapsed_ms;
  x = ms => from === to ? (left + right) / 2 : left + (right - left) * (ms - from) / (to - from);
  y = v => bottom - (bottom - 25) * v / max;
  for (let i = 0; i <= 4; i++) {
    const amount = max * i / 4;
    shape("line", {x1:left,y1:y(amount),x2:right,y2:y(amount),class:"grid"});
    shape("text", {x:left-9,y:y(amount)+4,"text-anchor":"end"}, value(amount));
  }
  const ticks = to === from ? 1 : width > 660 ? 6 : 3;
  for (let i = 0; i < ticks; i++) {
    const time = from + (to - from) * i / Math.max(1,ticks - 1);
    const align = ticks > 1 && i === ticks-1 ? "end" : "middle";
    shape("text", {x:x(time),y:height-9,"text-anchor":align}, duration(time));
  }
  for (const i of names.keys()) {
    let path = "", active = false;
    for (let j = 0; j < rows.length; j++) {
      const {s,v} = rows[j];
      if (v[i] == null) { active = false; continue; }
      const a = x(s.elapsed_ms), b = y(v[i]);
      if (!active && rows[j+1]?.v[i] == null) {
        shape("circle", {cx:a,cy:b,r:4,class:"point " + colors[i]});
      }
      path += (active ? "L" : "M") + a.toFixed(2) + "," + b.toFixed(2);
      active = true;
    }
    if (path) shape("path", {d:path,class:"series " + colors[i]});
  }
  if (highest === null) {
    shape("text", {x:width/2,y:height/2,"text-anchor":"middle",class:"empty"}, tr("Sem leituras neste indicador"));
  }
  for (const {s} of marked) {
    const px = x(s.elapsed_ms);
    shape("line", {x1:px, y1:14, x2:px, y2:bottom, class:"eventLine"});
    shape("path", {d:"M"+px+",4l5,5 -5,5 -5,-5z",class:"marker"});
  }
  indicator = shape("g", {});
  read(Number(cursor.value));
}

function point(event) {
  if (!rows.length || !x) return;
  const at = event.clientX - plot.getBoundingClientRect().left;
  let best = 0, offset = Infinity;
  rows.forEach(({s},i) => {
    const distance = Math.abs(at - x(s.elapsed_ms));
    if (distance < offset) { best = i; offset = distance; }
  });
  read(best);
}
plot.addEventListener("pointermove", point);
plot.addEventListener("click", point);
new ResizeObserver(draw).observe(plot);

export function timeline(samples) {
  rows = samples.map((s,i) => ({s,d:interval(samples, i)}));
  cursor.max = Math.max(0,rows.length-1);
  cursor.value = cursor.max;
  const markers = $("markers");
  markers.replaceChildren();
  if (!rows.length) {
    indicator = null;
    plot.replaceChildren();
    $("reading").replaceChildren();
    $("legend").replaceChildren();
    $("plotNote").replaceChildren();
    cursor.removeAttribute("aria-valuetext");
    return;
  }
  for (const [index, {s}] of rows.entries()) {
    if (!s.issue) continue;
    const button = text("button", duration(s.elapsed_ms) + " · " + tr(issues[s.issue]));
    button.onclick = () => read(index);
    markers.append(button);
  }
  draw();
}
