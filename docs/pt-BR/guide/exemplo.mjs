// Fictional readings for trying the charts. Never merge these with an import.
import {counters} from "./analise.mjs";

function simulated(policy, n) {
  const totals = Object.fromEntries(counters.map(key => [key, 0]));
  const samples = [];
  const local = policy === "isolated";
  const community = policy === "community";
  for (let i = 1; i <= 60; i++) {
    const congested = !local && i >= 26 && i <= 32;
    const relay = congested && !community ? 2 : 0;
    const peers = i === 41 ? 2 : 3;
    const signal = Math.round(5 * Math.sin(i / 3) + 2 * Math.cos(i));
    const ping = local ? 3 : 40 + signal + (congested ? 75 : 0);
    const sends = i > 4 && i <= 24, watches = i >= 26 && i < 57;
    const rate = congested ? Math.max(21, 32 + 2 * signal) : Math.min(60, 60 + Math.round(signal / 5));
    const source = sends ? 13_000_000 + signal * 200_000 : 0;
    const receive = watches ? 12_000_000 + signal * 500_000 : 0;
    const forward = community ? receive : 0;
    const copies = local ? 3 : community ? 1 : 2;
    const lost = local ? 0 : congested ? 41 : i % 5 === 0 ? 2 : 0;
    const reconnect = i === 42 ? 1 : 0;

    totals.opens += (i === 1 ? 3 : 0) + reconnect;
    totals.reconnects += reconnect;
    totals.handovers += Number(i === 41);
    const prior = samples.at(-1)?.gauges.relay ?? relay;
    totals.path_to_relay += Math.max(0, relay - prior);
    totals.path_to_direct += Math.max(0, prior - relay);
    totals.departures += Number(i === 41);
    totals.voice_gap += lost;
    totals.voice_in += 2000 - lost;
    totals.voice_reordered += local ? 0 : congested ? 9 : i % 3;
    totals.voice_late += Math.floor(lost / 3);
    totals.voice_concealed += Math.min(lost, 30);
    totals.quic_sent += local ? 0 : 2400;
    totals.quic_lost += lost;
    totals.up_bytes += source * copies + 380_000 + forward;
    totals.down_bytes += receive + 420_000;
    totals.video_source_bytes += source * copies;
    totals.video_avoided_bytes += source * (3 - copies);
    totals.forwarded_bytes += forward;
    totals.video_encoded += sends ? 600 : 0;
    totals.video_received += watches ? rate * 10 : 0;
    totals.video_displayed += watches ? rate * 10 : 0;
    totals.video_dropped += watches ? (60 - rate) * 10 : 0;
    totals.video_gaps += congested && i % 3 === 0 ? 1 : 0;
    totals.video_fallbacks += Number(i === 28 && !local);
    totals.rekeys += Number(i === 5 || i === 24);
    totals.game_in += watches ? 1000 : 0;
    const issue = i === 27 && !local ? "voice" : i === 31 && !local ? "video" : i === 41 ? "connection" : null;
    samples.push({
      elapsed_ms: i * 10000, issue,
      gauges: {peers, voice: peers + 1, relay, direct: peers - relay,
        video: sends ? {role: "source", height: 1080, target_fps: 60, viewers: 3, helpers: local ? 0 : 1}
          : watches ? {role: "viewer", height: 1080, target_fps: 60, viewers: null, helpers: null} : null,
        fps_in: watches ? rate : 0, fps_out: sends ? 60 : 0,
        cpu_permille: 63 + 4 * signal + (watches ? 70 : 0), memory_mib: 210 + i},
      totals: {...totals},
      rtt_p50_ms: ping, rtt_p95_ms: ping + (local ? 1 : 12 + (congested ? 40 + 5 * signal : 0)),
      jitter_p95_ms: congested ? 22 + signal : 3,
      video_transit_p95_ms: watches ? Math.round(ping / 2) + (congested ? 65 : 12) : null,
      handover_max_ms: i === 41 ? 520 : null,
      voice_interval_max_ms: i === 26 && relay ? 985 : 15 + Math.abs(signal) + (congested ? 49 : 0),
      first_frame_max_ms: i === 26 ? (local ? 180 : 430) : null,
      decode_interval_max_ms: watches ? (congested ? 120 + (i === 31 ? 640 : 0) : 23 + signal) : null,
    });
  }
  return {build: [1, 2, 0], report: {schema: 1, draft: 1, run: "rDEMO00000000000" + n, policy, samples}};
}

export const example = () => ["hybrid", "community", "isolated"].map(simulated);
