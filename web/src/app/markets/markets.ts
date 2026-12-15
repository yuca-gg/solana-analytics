import { int } from "../../format";
import type { Schemas } from "@/lib/atlasApi";

type DexPair = Schemas["DexPair"];

export const arbs = (n: number): string => `${int(n)} ${n === 1 ? "arb" : "arbs"}`;

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/// Squarified treemap (Bruls, Huizing, van Wijk): one rectangle per value, in the order given, that
/// together fill the `w` by `h` box, each area in proportion to its value. Values must be positive
/// and descending.
export function squarify(values: readonly number[], w: number, h: number): Rect[] {
  const out: Rect[] = [];
  const scale = (w * h) / values.reduce((s, v) => s + v, 0);
  let box: Rect = { x: 0, y: 0, w, h };
  for (let i = 0; i < values.length; ) {
    // Fill a row along the box's short side for as long as its worst cell gets squarer.
    const side = Math.min(box.w, box.h);
    let sum = 0;
    let worst = Infinity;
    let end = i;
    for (; end < values.length; end++) {
      const s = (sum + values[end]) * scale;
      const ratio = Math.max((side * side * values[i] * scale) / (s * s), (s * s) / (side * side * values[end] * scale));
      if (ratio > worst) break;
      worst = ratio;
      sum += values[end];
    }
    const depth = (sum * scale) / side;
    let at = 0;
    for (; i < end; i++) {
      const len = (values[i] / sum) * side;
      out.push(box.w >= box.h ? { x: box.x, y: box.y + at, w: depth, h: len } : { x: box.x + at, y: box.y, w: len, h: depth });
      at += len;
    }
    box = box.w >= box.h ? { ...box, x: box.x + depth, w: box.w - depth } : { ...box, y: box.y + depth, h: box.h - depth };
  }
  return out;
}

export interface Flow {
  /// DEX labels summed here: one, or every DEX of the "Other" group.
  dexes: string[];
  /// Two-leg arb value that bought here, and that sold here.
  buy: number;
  sell: number;
}

/// Two-leg arb value by DEX, most first, the DEXes past `keep` in one last group. An arb's value
/// counts half for each leg, so `(buy + sell) / 2` adds up to the value of all pairs.
export function flows(pairs: readonly DexPair[], keep: number): Flow[] {
  const by = new Map<string, Flow>();
  const at = (d: string) => by.get(d) ?? by.set(d, { dexes: [d], buy: 0, sell: 0 }).get(d)!;
  for (const p of pairs) {
    at(p.buy_dex).buy += p.arb_value_usd;
    at(p.sell_dex).sell += p.arb_value_usd;
  }
  const all = [...by.values()].sort((a, b) => b.buy + b.sell - a.buy - a.sell);
  // A group of one would only hide a name.
  if (all.length <= keep + 1) return all;
  const rest = all.slice(keep);
  return [...all.slice(0, keep), { dexes: rest.flatMap((f) => f.dexes), buy: rest.reduce((s, f) => s + f.buy, 0), sell: rest.reduce((s, f) => s + f.sell, 0) }];
}

/// Value and arbs of each (bought on, sold on) cell over the groups of `flows`.
export function matrix(pairs: readonly DexPair[], groups: readonly Flow[]): { usd: number; arbs: number }[][] {
  const index = new Map(groups.flatMap((g, i) => g.dexes.map((d) => [d, i] as const)));
  const cells = groups.map(() => groups.map(() => ({ usd: 0, arbs: 0 })));
  for (const p of pairs) {
    const c = cells[index.get(p.buy_dex)!][index.get(p.sell_dex)!];
    c.usd += p.arb_value_usd;
    c.arbs += p.arb_count;
  }
  return cells;
}
