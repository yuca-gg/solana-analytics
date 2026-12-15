import { date, hms, span } from "../format";
import type { Ident } from "./atlas";
import type { Schemas } from "./atlasApi";
import type { DataSource } from "./dataSource";

// The arb feed's player: given the arbs and a clock, which rows are on show, and what the feed may
// call itself. Pure functions: the component brings the time.

/// Rows on show at most, and arbs a live feed keeps waiting at most.
export const ROWS = 30;
/// How long a live feed waits between two questions.
export const POLL_MS = 2000;
/// A feed is live only while its last block is younger than this.
export const FRESH_MS = 60_000;
/// Arbs land in bursts. A live feed shows its queue at an even pace: one arb a second at most, faster
/// when the whole queue would take longer than `DRAIN_MS`.
const GAP_MS = 1000;
const DRAIN_MS = 8000;
/// A slot's length, for arbs that share a block time of one second.
const SLOT_MS = 210;
/// The clock never moves more than this between two ticks: a suspended tab resumes where it stopped.
const STEP_MS = 1000;
/// How long a replay rests on its last row before it starts again.
const REST_MS = 5000;

/// The event a landed arb sends on `window` for the map, with a `Landed`.
export const LANDED = "atlas:arb";
export interface Landed {
  mint: string;
  usd: number;
}

/// An arb as the browser gets it: the contract's `FeedArb` with the fields a row shows, its token's
/// identity and whether that token has a page.
export type FeedRow = Pick<Schemas["FeedArb"], "signature" | "slot" | "time" | "mint" | "profit_usd" | "trigger_distance" | "app"> & {
  route: string[];
  trigger: Pick<Schemas["FeedTrigger"], "side" | "value_usd"> | null;
  token: Ident | null;
  page: boolean;
};
export interface ArbFeed {
  as_of: Schemas["AsOf"];
  /// The age of `as_of` by the server's clock when it answered: the browser's may be wrong.
  age_ms: number;
  next_cursor: string;
  arbs: FeedRow[];
}

/// A saved answer is never live, however young, and neither is an API that stopped following the chain.
export const isLive = (source: DataSource, ageMs: number): boolean => source === "live" && ageMs < FRESH_MS;

export interface Play {
  mode: "live" | "replay";
  /// Arbs in the order they show, each with its moment on the player's own clock `t`, all in ms.
  arbs: FeedRow[];
  at: number[];
  t: number;
  /// The caller's clock at the last tick.
  now: number | null;
}

/// How many of the player's arbs have shown, and the rows on show, newest first.
export function due(p: Play): number {
  const i = p.at.findIndex((a) => a > p.t);
  return i < 0 ? p.at.length : i;
}
export const rows = (p: Play): FeedRow[] => p.arbs.slice(Math.max(0, due(p) - ROWS), due(p)).reverse();

/// A replay: `t` is block time, arbs a slot apart show a slot apart, each within its own second. It
/// opens on the first rows.
export function replay(arbs: FeedRow[]): Play {
  const at: number[] = [];
  arbs.forEach((a, i) => {
    const s = Date.parse(a.time);
    const next = i ? at[i - 1] + (a.slot - arbs[i - 1].slot) * SLOT_MS : s;
    at.push(Math.max(at[i - 1] ?? s, Math.min(Math.max(next, s), s + 999)));
  });
  return { mode: "replay", arbs, at, t: opening(at), now: null };
}
const opening = (at: number[]) => at[Math.min(ROWS, Math.ceil(at.length / 2)) - 1] ?? 0;

/// A live feed that opens on the latest rows.
export function follow(arbs: FeedRow[]): Play {
  const last = arbs.slice(-ROWS);
  return { mode: "live", arbs: last, at: last.map(() => 0), t: 0, now: null };
}

/// New arbs for a live feed, queued behind the ones that wait.
export function add(p: Play, arbs: FeedRow[]): Play {
  const have = new Set(p.arbs.map((a) => a.signature));
  const fresh = arbs.filter((a) => !have.has(a.signature));
  if (!fresh.length) return p;
  const n = due(p);
  const old = p.arbs.slice(Math.max(0, n - ROWS), n);
  const waiting = [...p.arbs.slice(n), ...fresh].slice(-ROWS);
  const gap = Math.min(GAP_MS, DRAIN_MS / waiting.length);
  const start = Math.max(p.t + 1, (p.at[n - 1] ?? 0) + gap);
  const at = waiting.map((_, i) => start + i * gap);
  return { ...p, arbs: [...old, ...waiting], at: [...p.at.slice(Math.max(0, n - ROWS), n), ...at] };
}

/// The player at the caller's clock `now`. Its own clock moves only while `running`.
export function advance(p: Play, now: number, running: boolean): Play {
  const t = running && p.now != null ? p.t + Math.min(Math.max(0, now - p.now), STEP_MS) : p.t;
  const over = p.mode === "replay" && p.at.length > 0 && t > p.at[p.at.length - 1] + REST_MS;
  return { ...p, t: over ? opening(p.at) : t, now };
}

/// What the feed says it is, and since when or at what time. `ageMs` is the last block's age now.
export function label(p: Play, source: DataSource, ageMs: number): [word: string, detail: string] {
  if (p.mode === "replay") return ["Replay", `${date(p.t)}, ${hms(p.t)} UTC`];
  if (isLive(source, ageMs)) return ["Live", `Last block ${Math.max(0, Math.round(ageMs / 1000))} s ago`];
  return ["Stopped", `No new block for ${span(ageMs / 1000)}`];
}
