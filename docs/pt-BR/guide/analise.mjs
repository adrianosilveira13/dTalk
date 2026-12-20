// Pure, offline analysis of the typed export. No filesystem or network access.
export const modes = Object.freeze({isolated: "Isolado", hybrid: "Híbrido", community: "Comunitário"});
export const issues = Object.freeze({voice: "Voz", video: "Vídeo", connection: "Conexão"});
const playout = ["voice_reordered", "voice_late", "voice_concealed"];
const transitions = ["path_to_relay", "path_to_direct"];
export const counters = [
  "up_bytes", "down_bytes", "forwarded_bytes", "opens", "reconnects",
  "departures", "handovers", "quic_sent", "quic_lost", "voice_in", "voice_gap",
  "game_in", "video_encoded", "video_received", "video_displayed", "video_dropped",
  "queue_dropped", "rekeys", "video_source_bytes", "video_avoided_bytes",
  "video_fallbacks", "video_gaps", ...playout, ...transitions
];
const gauges = ["peers", "voice", "direct", "relay", "fps_in", "fps_out", "cpu_permille", "memory_mib"];
function videoContext(v, peers, policy) {
  if (v == null) return; // An idle sample, or an export without this extension.
  fields(v, ["role", "height", "target_fps", "viewers", "helpers"]);
  check(["source","viewer","helper"].includes(v.role));
  check([720,1080,1440].includes(v.height) && [30,60].includes(v.target_fps));
  if (v.role === "source") {
    check(integer(v.viewers) && v.viewers <= peers);
    check(integer(v.helpers) && v.helpers <= v.viewers);
    if (policy === "isolated") check(v.helpers === 0);
  } else {
    check(v.helpers === null && v.viewers === null);
    if (v.role === "helper") check(policy === "community");
  }
}
const estimates = ["rtt_p50_ms", "rtt_p95_ms", "jitter_p95_ms", "video_transit_p95_ms", "handover_max_ms"];
const timings = ["first_frame_max_ms", "decode_interval_max_ms", "voice_interval_max_ms"];
const videoFields = ["role", "height", "target_fps", "viewers", "helpers"];
const columns = ["build", "schema", "draft", "run", "policy", "elapsed_ms", ...gauges, ...estimates,
  ...counters, ...timings, "video_role", "video_height", "video_target_fps", "viewers", "helpers", "issue"];
const ordinal = /^[1-9]$|^[12][0-9]$|^30$/;
const legacy = /^r[A-Za-z0-9_-]{16}$/;
const sampleKeys = ["elapsed_ms", "issue", "totals", "gauges", ...estimates, ...timings];
const maxRows = 300000;
const integer = n => Number.isSafeInteger(n) && n >= 0;
const ratio = (a, b) => b ? a / b : null;
const blank = () => Object.fromEntries(counters.map(name => [name, 0]));

function check(ok) {
  if (!ok) throw new Error("Use um arquivo JSON ou CSV completo, exportado pelo Manga.");
}

// The application writes a fixed, unquoted, comma-separated numeric format.
// Accept only its complete schema. Never guess spreadsheet delimiters, strip
// formula prefixes, infer text columns or use a user-supplied object key.
export function parseCsv(text) {
  check(typeof text === "string" && text.length <= 256 * 1024 * 1024);
  const expected = columns.join(",");
  const lines = text.replace(/^\uFEFF/, "").split(/\r?\n/, 30 * 8640 + 3);
  if (lines.at(-1) === "") lines.pop();
  check(lines.length > 1 && lines.length <= 30 * 8640 + 1 && lines[0] === expected);
  const number = value => {
    check(/^(0|[1-9][0-9]{0,15})$/.test(value));
    const result = Number(value);
    check(integer(result));
    return result;
  };
  const optional = value => value === "" ? null : number(value);
  const runs = new Map();
  for (let i = 1; i < lines.length; ++i) {
    check(lines[i].length <= 1024);
    const row = lines[i].split(",");
    check(row.length === columns.length);
    const [build, schema, draft, run, policy, elapsed] = row;
    check(/^\d{1,5}\.\d{1,5}\.\d{1,5}$/.test(build) && schema === "1" && draft === "1");
    check((ordinal.test(run) || legacy.test(run)) && ["Isolated", "Hybrid", "Community"].includes(policy));
    let item = runs.get(run);
    if (!item) {
      check(runs.size < 30);
      item = {build: build.split(".").map(number), report: {schema: 1, draft: 1, run,
        policy: policy.toLowerCase(), samples: []}};
      runs.set(run, item);
    }
    check(item.build.join(".") === build && item.report.policy === policy.toLowerCase()
      && item.report.samples.length < 8640);
    const sample = {elapsed_ms: number(elapsed), gauges: {}, totals: {}};
    let pos = 6;
    for (const key of gauges) sample.gauges[key] = number(row[pos++]);
    for (const key of estimates) sample[key] = optional(row[pos++]);
    for (const key of counters) sample.totals[key] = number(row[pos++]);
    for (const key of timings) sample[key] = optional(row[pos++]);
    const [role, height, fps, viewers, helpers, issue] = row.slice(pos);
    if (role === "") {
      check(!height && !fps && !viewers && !helpers);
      sample.gauges.video = null;
    } else {
      sample.gauges.video = {role, height: number(height), target_fps: number(fps),
        viewers: optional(viewers), helpers: optional(helpers)};
    }
    sample.issue = issue || null;
    item.report.samples.push(sample);
  }
  return [...runs.values()];
}

function fields(obj, allowed) {
  check(obj && typeof obj === "object" && !Array.isArray(obj));
  check(Object.keys(obj).every(key => allowed.includes(key)));
}

function validate(item) {
  fields(item, ["report", "build"]);
  check(Array.isArray(item.build) && item.build.length === 3 && item.build.every(n => integer(n) && n <= 65535));
  const report = item.report;
  fields(report, ["run", "policy", "schema", "draft", "samples"]);
  check(report.schema === 1 && report.draft === 1 && typeof report.policy === "string" && Object.hasOwn(modes, report.policy));
  check(typeof report.run === "string" && (ordinal.test(report.run) || legacy.test(report.run)));
  check(Array.isArray(report.samples) && report.samples.length > 0 && report.samples.length <= 8640);
  let last = null;
  const hasPlayout = report.samples[0]?.totals?.voice_reordered !== undefined;
  const hasTransitions = report.samples[0]?.totals?.path_to_direct !== undefined;
  for (const s of report.samples) {
    fields(s, sampleKeys);
    check(integer(s.elapsed_ms) && s.elapsed_ms >= (last?.elapsed_ms ?? 0));
    check(s.issue == null || (typeof s.issue === "string" && Object.hasOwn(issues, s.issue)));
    fields(s.gauges, [...gauges, 'video']);
    fields(s.totals, counters);
    for (const key of estimates) check(s[key] === null || (integer(s[key]) && s[key] <= 4294967295));
    // Earlier exports lack some optional timings.
    for (const key of timings) {
      if (Object.hasOwn(s, key)) check(s[key] === null || (integer(s[key]) && s[key] <= 4294967295));
    }
    for (const key of gauges) check(integer(s.gauges[key]) && s.gauges[key] <= 4294967295);
    const g = s.gauges;
    videoContext(g.video, g.peers, report.policy);
    check(g.peers <= 11 && g.voice <= 12 && g.direct + g.relay <= g.peers && g.cpu_permille <= 1000);
    if (hasPlayout) {
      check(s.totals.voice_reordered <= s.totals.voice_in && s.totals.voice_concealed <= s.totals.voice_gap);
    }
    for (const key of counters) {
      if ((!hasPlayout && playout.includes(key)) || (!hasTransitions && transitions.includes(key))) {
        check(!Object.hasOwn(s.totals, key));
        continue;
      }
      check(integer(s.totals[key]) && s.totals[key] >= (last?.totals[key] ?? 0));
    }
    last = s;
  }
  return {build: item.build.join("."), mode: report.policy, id: report.run, samples: report.samples};
}

// 2.x restarts numbering at 1 in every export. A matching ordinal alone is
// never evidence that two recordings are the same. Compare only fully
// validated data and keep duplicates inside a single export distinct.
function sameRecording(a, b) {
  if (a.mode !== b.mode || a.build !== b.build || a.samples.length !== b.samples.length
      || a.samples.at(-1).elapsed_ms !== b.samples.at(-1).elapsed_ms) return false;
  const same = (x, y, keys) => keys.every(k => x?.[k] === y?.[k]);
  return a.samples.every((x,i) => {
    const y = b.samples[i];
    return x.elapsed_ms === y.elapsed_ms && x.issue === y.issue
      && same(x,y,estimates) && same(x,y,timings) && same(x.totals,y.totals,counters)
      && same(x.gauges,y.gauges,gauges) && same(x.gauges.video,y.gauges.video,videoFields);
  });
}

export function merge(current, input) {
  check(Array.isArray(input) && input.length > 0 && input.length <= 30);
  const result = new Map(current);
  const claimed = new Set();
  const first = input[0]?.report?.run;
  const anonymous = typeof first === "string" && ordinal.test(first);
  for (const [index, item] of input.entries()) {
    const run = validate(item);
    if (anonymous) {
      check(run.id === String(index + 1));
      let duplicate = false;
      for (const prior of current.values()) {
        if (legacy.test(prior.id) || claimed.has(prior.id) || !sameRecording(prior, run)) continue;
        claimed.add(prior.id);
        duplicate = true;
        break;
      }
      if (duplicate) continue;
      // Ephemeral key for this page only. Never write it to the CSV.
      if (result.has(run.id)) run.id = "local-" + (result.size + 1);
      result.set(run.id, run);
      continue;
    }
    check(legacy.test(run.id));
    const old = result.get(run.id);
    if (old) {
      check(old.build === run.build && old.mode === run.mode);
      const at = samples => samples.at(-1).elapsed_ms;
      if (at(run.samples) < at(old.samples)
          || (at(run.samples) === at(old.samples) && run.samples.length <= old.samples.length)) continue;
    }
    result.set(run.id, run);
  }
  let count = 0;
  for (const run of result.values()) count += run.samples.length;
  if (count > maxRows || result.size > 1000)
    throw new Error("Limite de 300 mil amostras ou 1.000 sessões. Divida a análise em grupos.");
  return result;
}

export function interval(samples, index) {
  const s = samples[index], prev = samples[index - 1];
  // After retention rollover the first row has no time-local baseline.
  const partial = index === 0 && samples.length === 8640 && s.elapsed_ms > 20000;
  const duration = partial ? 0 : s.elapsed_ms - (prev?.elapsed_ms ?? 0);
  const delta = key => partial ? 0 : s.totals[key] - (prev?.totals[key] ?? 0);
  const lost = delta("voice_gap");
  return {
    duration,
    upload: ratio(delta("up_bytes") * 0.008, duration),
    download: ratio(delta("down_bytes") * 0.008, duration),
    voiceGap: ratio(lost, lost + delta("voice_in")),
    reordered: s.totals.voice_reordered == null || !duration ? null : delta("voice_reordered"),
    late: s.totals.voice_late == null || !duration ? null : delta("voice_late"),
    concealed: s.totals.voice_concealed == null || !duration ? null : delta("voice_concealed"),
    toDirect: s.totals.path_to_direct == null || !duration ? null : delta("path_to_direct"),
    toRelay: s.totals.path_to_relay == null || !duration ? null : delta("path_to_relay"),
    reconnects: delta("reconnects"),
    handovers: delta("handovers"),
    gaps: delta("video_gaps"),
    fallbacks: delta("video_fallbacks"),
    dropped: delta("queue_dropped"),
  };
}

export function summarize(runs) {
  const data = {count: 0, elapsed: 0, voiceTime: 0, peakVoice: 0, directTime: 0, relayTime: 0,
    maxRtt: null, maxJitter: null, maxVideo: null, maxHandover: null, peakCpu: null, peakMemory: null,
    maxFirstFrame: null, maxDecodeInterval: null, maxVoiceInterval: null,
    marks: {voice: 0, video: 0, connection: 0}, totals: blank(), partial: false};
  function high(name, value) {
    if (value != null && (data[name] === null || value > data[name])) data[name] = value;
  }
  for (const {samples} of runs) {
    const end = samples.at(-1);
    data.count++;
    data.elapsed += end.elapsed_ms;
    for (const key of counters) {
      const previous = data.totals[key];
      data.totals[key] = previous == null || end.totals[key] == null ? null : previous + end.totals[key];
    }
    for (const [index, s] of samples.entries()) {
      const g = s.gauges;
      const dt = interval(samples, index).duration;
      if (index === 0 && dt === 0 && s.elapsed_ms > 0) data.partial = true;
      if (g.voice >= 2) data.voiceTime += dt;
      data.peakVoice = Math.max(data.peakVoice, g.voice);
      data.directTime += g.direct * dt;
      data.relayTime += g.relay * dt;
      if (s.issue) data.marks[s.issue]++;
      high("maxRtt", s.rtt_p95_ms);
      high("maxJitter", s.jitter_p95_ms);
      high("maxVideo", s.video_transit_p95_ms);
      high("maxHandover", s.handover_max_ms);
      high("maxFirstFrame", s.first_frame_max_ms);
      high("maxDecodeInterval", s.decode_interval_max_ms);
      high("maxVoiceInterval", s.voice_interval_max_ms);
      if (g.memory_mib) {
        high("peakCpu", g.cpu_permille / 10);
        high("peakMemory", g.memory_mib);
      }
    }
  }
  const t = data.totals;
  data.gap = ratio(t.voice_gap, t.voice_gap + t.voice_in);
  data.quicLoss = ratio(t.quic_lost, t.quic_sent);
  data.directShare = ratio(data.directTime, data.directTime + data.relayTime);
  data.savedShare = ratio(t.video_avoided_bytes, t.video_avoided_bytes + t.video_source_bytes);
  return data;
}

export function groups(runs) {
  const byKey = new Map();
  for (const run of runs) {
    const key = run.build + "/" + run.mode;
    if (!byKey.has(key)) byKey.set(key, []);
    byKey.get(key).push(run);
  }
  return [...byKey.values()].map(list => ({
    build: list[0].build, mode: list[0].mode, ...summarize(list)
  }));
}

/** Estimate media rates only where both endpoints describe the same activity.
 * A missing baseline, no viewers or an observed plan change is excluded. */
export function delivery({samples}) {
  const formats = new Set();
  let sourceMs = 0, viewerMs = 0, audienceMs = 0, helpedMs = 0;
  let sourceBytes = 0, decoded = 0, sent = 0, skippedMs = 0;
  for (const [i, s] of samples.entries()) {
    const current = s.gauges.video;
    if (current) formats.add(current.height + "p" + current.target_fps);
    const prev = samples[i - 1];
    const prior = prev?.gauges.video;
    const dt = s.elapsed_ms - (prev?.elapsed_ms ?? 0);
    if (!dt || (!current && !prior)) continue;
    if (!current || !prior || prior.role !== current.role ||
        prior.height !== current.height || prior.target_fps !== current.target_fps ||
        prior.viewers !== current.viewers || prior.helpers !== current.helpers) {
      skippedMs += dt;
      continue;
    }
    const delta = key => s.totals[key] - prev.totals[key];
    if (current.role === "source" && current.viewers > 0) {
      sourceMs += dt;
      audienceMs += dt * current.viewers;
      sourceBytes += delta("video_source_bytes");
      sent += delta("video_encoded");
      if (current.helpers > 0) helpedMs += dt;
    }
    if (current.role === "viewer" && (s.gauges.memory_mib > 0 || delta("video_displayed") > 0)) {
      viewerMs += dt;
      decoded += delta("video_displayed");
    }
  }
  return {
    formats: [...formats].sort(), sourceMs, viewerMs, skippedMs,
    uploadMbps: ratio(sourceBytes * 0.008, sourceMs),
    perViewerMbps: ratio(sourceBytes * 0.008, audienceMs),
    audience: ratio(audienceMs, sourceMs),
    helped: ratio(helpedMs, sourceMs),
    sendFps: ratio(sent * 1000, sourceMs),
    viewFps: ratio(decoded * 1000, viewerMs),
  };
}
