import { describe, expect, it } from "vitest";
import { type Candle, candles, lastBefore, moved, ohlcvPath } from "./candles";

const MIN = 60e3;
const at = (ms: number) => new Date(ms).toISOString();
const answer = (ohlcv_list: number[][]) => ({ data: { attributes: { ohlcv_list } } });

describe("price candles", () => {
  it("asks for whole candles up to the window's end", () => {
    const end = "2026-12-08T18:22:56Z";
    // The last second before 18:15 falls in the candle that ends there.
    expect(at(lastBefore("24h", end) * 1000)).toBe("2026-12-08T18:14:59.000Z");
    expect(at(lastBefore("30d", end) * 1000)).toBe("2026-12-08T15:59:59.000Z");
    expect(ohlcvPath("MINT", "7d", 1796752799)).toBe("/tokens/MINT/ohlcv/hour?aggregate=1&limit=168&before_timestamp=1796752799&currency=usd");
  });

  it("keeps the candles wholly inside the window, oldest first, and leaves gaps as gaps", () => {
    const t = (hm: string) => Date.parse(`2026-12-08T${hm}:00Z`) / 1000;
    const list = [[t("18:15"), 5, 5, 5, 5, 1], [t("18:00"), 4, 4, 4, 4, 1], [t("17:15"), 2, 3, 1, 2, 1], [t("17:00"), 1, 1, 1, 1, 1]];
    const got = candles(answer(list), "24h", "2026-12-08T17:10:00Z", "2026-12-08T18:22:56Z");
    expect(got.map((c) => at(c[0]).slice(11, 16))).toEqual(["17:15", "18:00"]);
    expect(got[0].slice(1)).toEqual([2, 3, 1, 2]);
  });

  it("reads an answer with no candles, or with a price that is not one, as none", () => {
    const [a, b] = ["2026-12-08T17:00:00Z", "2026-12-08T18:00:00Z"];
    expect(candles({ status: { error_code: 404 } }, "1h", a, b)).toEqual([]);
    expect(candles({}, "1h", a, b)).toEqual([]);
    expect(candles(answer([[Date.parse(a) / 1000, 1, 1, 0, 1, 1]]), "1h", a, b)).toEqual([]);
  });
});

describe("the quarter of buckets that moved most", () => {
  // 32 half-hour buckets, two 15-minute candles each; the price doubles in the first eight.
  const buckets = (n: number, arb: (i: number) => number) => Array.from({ length: n }, (_, i) => ({ t: at(i * 30 * MIN), end: at((i + 1) * 30 * MIN), a: arb(i), v: 10 }));
  const prices: Candle[] = Array.from({ length: 64 }, (_, i) => [i * 15 * MIN, 1, i < 16 ? 2 : 1, 1, 1]);

  it("shares arb value and volume over the widest ranges", () => {
    expect(moved("24h", prices, buckets(32, (i) => (i < 8 ? 9 : 1)))).toEqual({ arb: 72 / 96, volume: 0.25, buckets: 8, of: 32 });
  });

  it("says nothing on too few buckets, too little arb value, no candles or the other windows", () => {
    const b = buckets(32, () => 1);
    expect(moved("24h", prices, b.slice(0, 23))).toBeNull();
    expect(moved("24h", prices, buckets(32, () => 0.1))).toBeNull();
    expect(moved("24h", [], b)).toBeNull();
    expect(moved("1h", prices, b)).toBeNull();
    expect(moved("30d", prices, b)).toBeNull();
  });
});
