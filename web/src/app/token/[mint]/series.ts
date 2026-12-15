import { money, price } from "../../../format";

// A token's buckets and prices over the window, shared by the chart and its tables.

/// A price as the page prints it: some tokens have a supply of one, and cost millions.
export const px = (v: number): string => (v >= 1e5 ? money(v) : price(v));

/// One bucket: start time, arb value, non-wash volume, wash volume, arbs.
export type Bucket = [t: string, a: number, v: number, w: number, n: number];

export interface P {
  t: string;
  a: number;
  v: number;
  w: number;
  n: number;
  end: string;
  last: boolean;
  l: number | null;
}

export function points(buckets: Bucket[], end: string): P[] {
  return buckets.map(([t, a, v, w, n], i) => {
    const l = v > 0 ? (a / v) * 1000 : null;
    return { t, a, v, w, n, end: i + 1 < buckets.length ? buckets[i + 1][0] : end, last: i + 1 === buckets.length, l };
  });
}

/// The smallest round step (1, 2, 2.5 or 5 times a power of ten) that is at least `min`.
export function niceStep(min: number): number {
  const p = 10 ** Math.floor(Math.log10(min));
  return [1, 2, 2.5, 5, 10].map((k) => k * p).find((s) => s >= min)!;
}

/// Round prices inside a log scale's range, at most five: even steps while the range is small, then
/// 1, 2 and 5 times powers of ten.
export function priceTicks(lo: number, hi: number): number[] {
  if (hi / lo < 4) {
    const s = niceStep((hi - lo) / 4);
    return Array.from({ length: 6 }, (_, i) => (Math.ceil(lo / s) + i) * s).filter((v) => v <= hi);
  }
  let out: number[] = [];
  for (let e = Math.floor(Math.log10(lo)); e <= Math.log10(hi); e++) out.push(...[1, 2, 5].map((k) => k * 10 ** e).filter((v) => v >= lo && v <= hi));
  while (out.length > 5) out = out.filter((_, i) => i % 2 === 0);
  return out;
}

/// The stretches of time the chart reads out one at a time: cut wherever a bucket or a candle
/// starts or ends, so each holds at most one of either.
export function stretches(edges: readonly number[], start: number, end: number): [from: number, to: number][] {
  const cuts = [...new Set([start, ...edges.filter((e) => e > start && e < end), end])].sort((a, b) => a - b);
  return cuts.slice(1).map((to, i) => [cuts[i], to]);
}
