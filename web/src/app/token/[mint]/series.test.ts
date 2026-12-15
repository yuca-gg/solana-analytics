import { describe, expect, it } from "vitest";
import { priceTicks, px, stretches } from "./series";

describe("the token chart's axes", () => {
  it("puts at most five round prices inside the range, however wide", () => {
    for (const [lo, hi] of [[0.00151, 0.00166], [98.9, 103], [1.4e-10, 6.9e-5], [0.02, 1.9]]) {
      const t = priceTicks(lo, hi);
      expect(t.length).toBeGreaterThanOrEqual(2);
      expect(t.length).toBeLessThanOrEqual(5);
      expect(t.every((v) => v >= lo && v <= hi)).toBe(true);
    }
  });

  it("cuts time at every bucket and candle edge inside the window", () => {
    expect(stretches([0, 32, 15, 30, 45, 60], 0, 50)).toEqual([[0, 15], [15, 30], [30, 32], [32, 45], [45, 50]]);
  });
});

describe("a token's price", () => {
  it("stays short at both ends", () => {
    expect([2264701.26, 1234.5, 0.00001234].map(px)).toEqual(["$2.26M", "$1,234.50", "$0.00001234"]);
  });
});
