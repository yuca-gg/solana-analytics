import { describe, expect, it } from "vitest";
import { flows, matrix, squarify } from "./markets";

describe("squarify", () => {
  const values = [6, 6, 4, 3, 2, 2, 1];
  it("reproduces the layout of the squarified treemap paper", () => {
    const r = squarify(values, 6, 4);
    expect(r[0]).toEqual({ x: 0, y: 0, w: 3, h: 2 });
    expect(r[1]).toEqual({ x: 0, y: 2, w: 3, h: 2 });
    expect(r[2].w).toBeCloseTo(12 / 7);
    expect(r[2].h).toBeCloseTo(7 / 3);
  });
  it("gives each value its true share of the box, inside it and without overlap", () => {
    for (const [w, h] of [[1000, 400], [330, 500]]) {
      const vs = [...values, 0.4, 0.01, 0.0001];
      const total = vs.reduce((s, v) => s + v, 0);
      const r = squarify(vs, w, h);
      expect(r).toHaveLength(vs.length);
      r.forEach((c, i) => {
        expect((c.w * c.h) / (w * h)).toBeCloseTo(vs[i] / total, 9);
        expect(Math.min(c.x, c.y)).toBeGreaterThanOrEqual(0);
        expect(c.x + c.w).toBeLessThanOrEqual(w + 1e-6);
        expect(c.y + c.h).toBeLessThanOrEqual(h + 1e-6);
        for (const d of r.slice(i + 1)) {
          const over = Math.min(c.x + c.w, d.x + d.w) - Math.max(c.x, d.x) > 1e-6 && Math.min(c.y + c.h, d.y + d.h) - Math.max(c.y, d.y) > 1e-6;
          expect(over).toBe(false);
        }
      });
    }
  });
  it("draws nothing for no values", () => expect(squarify([], 10, 10)).toEqual([]));
});

describe("DEX pairs", () => {
  const pair = (buy_dex: string, sell_dex: string, arb_value_usd: number, arb_count = 1) => ({ buy_dex, sell_dex, arb_value_usd, arb_count });
  const pairs = [pair("a", "b", 10, 3), pair("b", "a", 4), pair("a", "a", 2), pair("c", "a", 1), pair("d", "b", 0.5), pair("d", "c", 0.25)];
  it("credits an arb half to each leg, so the DEXes add up to the pairs", () => {
    const f = flows(pairs, 9);
    expect(f[0]).toEqual({ dexes: ["a"], buy: 12, sell: 7 });
    expect(f.reduce((s, x) => s + (x.buy + x.sell) / 2, 0)).toBeCloseTo(17.75);
  });
  it("groups the small DEXes and keeps direction and totals", () => {
    const f = flows(pairs, 2);
    expect(f.map((x) => x.dexes)).toEqual([["a"], ["b"], ["c", "d"]]);
    const m = matrix(pairs, f);
    expect(m[0][1]).toEqual({ usd: 10, arbs: 3 });
    expect(m[1][0].usd).toBe(4);
    expect(m[2][2].usd).toBe(0.25);
    f.forEach((g, i) => {
      expect(m[i].reduce((s, c) => s + c.usd, 0)).toBeCloseTo(g.buy);
      expect(m.reduce((s, row) => s + row[i].usd, 0)).toBeCloseTo(g.sell);
    });
  });
  it("does not group a single DEX", () => expect(flows(pairs, 3)).toHaveLength(4));
});
