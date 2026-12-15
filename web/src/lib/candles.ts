import type { TimeWindow } from "./windows";

// Price candles from CoinGecko's on-chain API: which ones a window needs, how its answer is read,
// and how they line up with the Atlas's buckets. No imports at run time, so `scripts/snapshot.mts`
// asks for the same candles the live page does.

/// The candles of each window: CoinGecko's timeframe and aggregate, a candle's seconds, how many
/// cover the window, and the size in words.
export const CANDLES = {
  "1h": { timeframe: "minute", aggregate: 1, secs: 60, limit: 60, name: "1-minute" },
  "24h": { timeframe: "minute", aggregate: 15, secs: 900, limit: 96, name: "15-minute" },
  "7d": { timeframe: "hour", aggregate: 1, secs: 3600, limit: 168, name: "1-hour" },
  "30d": { timeframe: "hour", aggregate: 4, secs: 14400, limit: 180, name: "4-hour" },
} as const satisfies Record<TimeWindow, unknown>;

/// One candle: its start in ms, and USD prices.
export type Candle = [t: number, open: number, high: number, low: number, close: number];

/// The `before_timestamp` that makes the last candle the last whole one before the window's end:
/// CoinGecko includes the candle that contains the timestamp, trades after it too.
export const lastBefore = (w: TimeWindow, end: string): number => Math.floor(Date.parse(end) / 1000 / CANDLES[w].secs) * CANDLES[w].secs - 1;

/// The path and query of a token's candles under `/onchain/networks/solana`. They come from the
/// token's most liquid pool, and an interval with no swap there has no candle.
/// Docs: https://docs.coingecko.com/reference/token-ohlcv-token-address (read 2026-12-12)
export function ohlcvPath(mint: string, w: TimeWindow, before: number): string {
  const c = CANDLES[w];
  return `/tokens/${mint}/ohlcv/${c.timeframe}?aggregate=${c.aggregate}&limit=${c.limit}&before_timestamp=${before}&currency=usd`;
}

/// The candles in CoinGecko's answer that lie wholly inside the window, oldest first. An answer
/// with no candles (its 404 for a token it does not track, too) gives none.
export function candles(answer: unknown, w: TimeWindow, start: string, end: string): Candle[] {
  const list = (answer as { data?: { attributes?: { ohlcv_list?: number[][] } } } | null)?.data?.attributes?.ohlcv_list ?? [];
  const size = CANDLES[w].secs * 1000;
  return list
    .map(([t, o, h, l, c]): Candle => [t * 1000, o, h, l, c])
    .filter(([t, ...p]) => t >= Date.parse(start) && t + size <= Date.parse(end) && p.every((v) => v > 0 && Number.isFinite(v)))
    .sort((a, b) => a[0] - b[0]);
}

/// Fewer buckets than this with a price say nothing about the quarter that moved most.
const MIN_BUCKETS = 24;
/// Less arb value than this, in USD, is a handful of arbs.
const MIN_ARB = 20;

/// The share of the arb value and of the volume that fell in the quarter of buckets whose price
/// ranged widest (high over low, over the candles that touch the bucket). Null when the window has
/// too few priced buckets or too little arb value, and for the 1h and 30d candles: one is finer than
/// any use, the other spans eight buckets.
export function moved(w: TimeWindow, cs: readonly Candle[], buckets: readonly { t: string; end: string; a: number; v: number }[]) {
  if (w !== "24h" && w !== "7d") return null;
  const size = CANDLES[w].secs * 1000;
  const priced = buckets.flatMap((b) => {
    const near = cs.filter(([t]) => t < Date.parse(b.end) && t + size > Date.parse(b.t));
    return near.length ? [{ a: b.a, v: b.v, range: Math.max(...near.map((c) => c[2])) / Math.min(...near.map((c) => c[3])) }] : [];
  });
  const sum = (xs: typeof priced, k: "a" | "v") => xs.reduce((s, x) => s + x[k], 0);
  const arb = sum(priced, "a");
  const volume = sum(priced, "v");
  if (priced.length < MIN_BUCKETS || arb < MIN_ARB || volume <= 0) return null;
  const top = [...priced].sort((x, y) => y.range - x.range).slice(0, Math.round(priced.length / 4));
  return { arb: sum(top, "a") / arb, volume: sum(top, "v") / volume, buckets: top.length, of: priced.length };
}
