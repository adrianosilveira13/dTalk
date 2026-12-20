import {test} from "node:test";
import assert from "node:assert/strict";
import {merge, groups, interval, summarize, delivery, parseCsv} from "../docs/pt-BR/guide/analise.mjs";
import {example} from "../docs/pt-BR/guide/exemplo.mjs";

test("overlapping exports are idempotent and cannot replace a newer recording", () => {
  const data = example();
  const short = structuredClone(data);
  short[0].report.samples.length = 4;
  let set = merge(new Map(), short);
  set = merge(merge(set, data), short);
  const all = summarize(set.values());
  assert.equal(all.count, 3);
  assert.equal(all.elapsed, 1_800_000);
  assert.equal(all.voiceTime, 1_800_000);
  assert.equal(all.peakVoice, 4);
  assert.deepEqual(all.marks, {voice: 2, video: 2, connection: 3});
  assert.equal(groups(set.values()).length, 3);
});

test("private ordinal IDs do not correlate different exports or lose duplicate rows in one file", () => {
  const [first, second] = example();
  first.report.run = second.report.run = "1";
  const all = merge(merge(new Map(), [first]), [second]);
  assert.equal(all.size, 2);
  assert.equal(merge(all, [structuredClone(first)]).size, 2);
  const copy = structuredClone(first);
  copy.report.run = "2";
  const twice = merge(all, [first, copy]);
  assert.equal(twice.size, 3);
  assert.equal(merge(twice, [first, copy]).size, 3);
  assert.throws(() => merge(all, [first, second]));
  for (const invalid of ["0", "31", "01", "-1", "private", 1, true, {}, []]) {
    const bad = structuredClone(first);
    bad.report.run = invalid;
    assert.throws(() => merge(all, [bad]));
  }
  assert.equal(all.size, 2);
});

test("only complete typed CSV exports reach analysis", () => {
  const header = "build,schema,draft,run,policy,elapsed_ms,peers,voice,direct,relay,fps_in,fps_out,cpu_permille,memory_mib,rtt_p50_ms,rtt_p95_ms,jitter_p95_ms,video_transit_p95_ms,handover_max_ms,up_bytes,down_bytes,forwarded_bytes,opens,reconnects,departures,handovers,quic_sent,quic_lost,voice_in,voice_gap,game_in,video_encoded,video_received,video_displayed,video_dropped,queue_dropped,rekeys,video_source_bytes,video_avoided_bytes,video_fallbacks,video_gaps,voice_reordered,voice_late,voice_concealed,path_to_relay,path_to_direct,first_frame_max_ms,decode_interval_max_ms,voice_interval_max_ms,video_role,video_height,video_target_fps,viewers,helpers,issue";
  const sample = "2.0.0,1,1,1,Isolated,1640,2,3,2,0,0,0,10,279,0,0,,,,418,418,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,,,,,,,,,voice";
  const csv = header + "\r\n" + sample + "\r\n";
  const imported = merge(new Map(), parseCsv(csv));
  assert.equal(imported.size, 1);
  assert.equal(summarize(imported.values()).marks.voice, 1);
  assert.equal(merge(imported, parseCsv(csv.replaceAll("\r", ""))).size, 1);
  for (const bad of [csv.replace("video_role", "server"), csv.replace("1640", "-3"),
    csv.replace("1640", "1e3"), csv.replace("Isolated", "<img>"), csv.replace("418", "=1+2"),
    csv.replace(",,,,,,,,,voice", ",,,,,40,,,,voice"), csv + sample + ",\n", header]) {
    assert.throws(() => merge(imported, parseCsv(bad)));
  }
  assert.equal(imported.size, 1);
});

test("denominators and units use deltas and link-time weighting", () => {
  const [run] = merge(new Map(), example()).values();
  const rows = structuredClone(run.samples.slice(0, 2));
  rows[0].elapsed_ms = 4000;
  rows[1].elapsed_ms = 10000;
  rows[0].gauges.direct = 3;
  rows[1].gauges.direct = 1;
  rows[1].gauges.relay = 2;
  rows[1].totals.up_bytes = rows[0].totals.up_bytes + 750000;
  rows[1].totals.voice_in = 3950;
  rows[1].totals.voice_gap = 50;
  assert.equal(interval(rows, 1).upload, 1);
  const data = summarize([{samples: rows}]);
  assert.equal(data.directShare, 0.6);
  assert.equal(data.gap, 0.0125);
  assert.equal(data.savedShare, null);
  assert.equal(data.maxVideo, null);
  assert.equal(data.totals.up_bytes, rows[1].totals.up_bytes);
});

test("malformed, decreasing, identity-bearing or oversized imports are rejected atomically", () => {
  const old = merge(new Map(), example());
  for (const alter of [
    s => { s.totals.up_bytes = -10; },
    s => { s.issue = "free text"; },
    s => { s.server = "unexpected"; },
    s => { s.totals.voice_in = 0; },
    s => { s.elapsed_ms = 5; },
    s => { s.gauges.voice = 65536; },
    s => { s.gauges.cpu_permille = 1001; },
    s => { s.gauges.video.role = "pilot"; },
    s => { s.gauges.video.title = "untrusted"; },
    s => { s.gauges.video.viewers = 12; },
    s => { s.gauges.video.helpers = 4; },
    s => { s.gauges.video.height = 100000; },
    s => { s.rtt_p95_ms = Infinity; },
    s => { s.first_frame_max_ms = "4"; },
    s => { s.decode_interval_max_ms = -1; },
    s => { s.voice_interval_max_ms = 2 ** 32; },
    s => { s.totals.path_to_relay = "1"; },
    s => { delete s.totals.path_to_direct; },
  ]) {
    const next = example();
    alter(next[0].report.samples[5]);
    assert.throws(() => merge(old, next));
  }
  assert.throws(() => merge(old, Array(31).fill(example()[0])));
  assert.equal(old.size, 3);
});

test("a missing first baseline after retention rollover cannot create a traffic spike", () => {
  const [run] = merge(new Map(), example()).values();
  const samples = Array(8640).fill(run.samples.at(-1));
  assert.equal(interval(samples, 0).upload, null);
  assert.equal(summarize([{samples}]).partial, true);
});

test("session comparison normalizes by time and audience without mixing transitions", () => {
  const [run] = merge(new Map(), example()).values();
  const samples = structuredClone(run.samples.slice(4, 9));
  let ms = 0, bytes = 0, frames = 0;
  for (const [i, s] of samples.entries()) {
    const dt = [10000, 5000, 10000, 15000, 10000][i];
    s.elapsed_ms = ms += dt;
    s.gauges.video.viewers = i < 2 ? 3 : 1;
    s.gauges.video.helpers = i < 2 ? 1 : 0;
    s.totals.video_source_bytes = bytes += (i < 2 ? 2500 : 1250) * dt;
    s.totals.video_encoded = frames += dt * .06;
  }
  const d = delivery({samples});
  assert.equal(d.sourceMs, 30000);
  assert.equal(d.skippedMs, 20000);
  assert.equal(d.helped, 1/6);
  assert.equal(d.audience, 4/3);
  assert.equal(d.uploadMbps, 350/30);
  assert.equal(d.perViewerMbps, 350/40);
  assert.equal(d.sendFps, 60);
  assert.equal(d.viewFps, null);
  assert.deepEqual(d.formats, ["1080p60"]);
});

test("viewer stall counts as zero and unmeasured or legacy media stays blank", () => {
  const [run] = merge(new Map(), example()).values();
  const samples = structuredClone(run.samples.slice(26, 28));
  samples[1].totals.video_displayed = samples[0].totals.video_displayed;
  assert.equal(delivery({samples}).viewFps, 0);
  assert.equal(delivery({samples}).uploadMbps, null);
  samples[1].gauges.video.target_fps = 30;
  assert.equal(delivery({samples}).viewFps, null);
  for (const s of samples) delete s.gauges.video;
  assert.equal(delivery({samples}).viewFps, null);
  const old = example();
  for (const s of old[0].report.samples) delete s.gauges.video;
  assert.equal(merge(new Map(), old).size, 3);
});

test("delayed voice blocks stay distinct from gaps and old captures remain readable", () => {
  const current = example().find(r => r.report.policy === "hybrid");
  const legacy = structuredClone(current);
  legacy.report.run = "r0000000000000007";
  for (const s of legacy.report.samples) {
    for (const key of ["voice_reordered", "voice_late", "voice_concealed"]) delete s.totals[key];
  }
  const data = merge(new Map(), [legacy, current]);
  const [old, latest] = data.values();
  const older = summarize([old]), now = summarize([latest]);
  assert.equal(older.gap, now.gap);
  assert.equal(older.totals.voice_late, null);
  assert.equal(summarize(data.values()).totals.voice_reordered, null);
  assert.equal(interval(old.samples, 26).reordered, null);
  const block = interval(latest.samples, 26);
  assert.equal(block.reordered, 9);
  assert.equal(block.late, 13);
  assert.equal(block.concealed, 30);
  assert.equal(block.voiceGap, 41 / 2000);
  current.report.samples.at(-1).totals.voice_concealed = 10000000;
  assert.throws(() => merge(data, [current]));
});

test("decoder peaks use only completed observations and tolerate old exports", () => {
  const set = example();
  const current = summarize(merge(new Map(), set).values());
  assert.equal(current.maxFirstFrame, 430);
  assert.equal(current.maxDecodeInterval, 760);
  for (const {report} of set) {
    for (const s of report.samples) {
      delete s.first_frame_max_ms;
      delete s.decode_interval_max_ms;
    }
  }
  const legacy = summarize(merge(new Map(), set).values());
  assert.equal(legacy.maxFirstFrame, null);
  assert.equal(legacy.maxDecodeInterval, null);
});

test("voice interruptions and in-place route switches survive grouping and old exports", () => {
  const current = example()[0];
  const legacy = structuredClone(current);
  legacy.report.run = "r0000000000000008";
  for (const s of legacy.report.samples) {
    delete s.voice_interval_max_ms;
    delete s.totals.path_to_relay;
    delete s.totals.path_to_direct;
  }
  const data = merge(new Map(), [legacy, current]);
  const [old, latest] = data.values();
  assert.equal(summarize([old]).maxVoiceInterval, null);
  assert.equal(summarize(data.values()).maxVoiceInterval, 985);
  assert.equal(summarize(data.values()).totals.path_to_direct, null);
  assert.equal(summarize([latest]).totals.path_to_relay, 2);
  assert.equal(interval(old.samples, 25).toDirect, null);
  assert.equal(interval(latest.samples, 25).toRelay, 2);
  assert.equal(interval(latest.samples, 26).toRelay, 0);
  assert.equal(interval(latest.samples, 32).toDirect, 2);
});
