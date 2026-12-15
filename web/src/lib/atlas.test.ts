import { describe, expect, it } from "vitest";
import { type Tok, type TokenType, byType, median, merged, pageMints, standing, stats, tok, top } from "./atlas";

const row = (mint: string, arb: number, vol: number, arbs = 1, coin: string | null = "coin", type: TokenType = "meme") => ({
  mint,
  leakage_rate: 0,
  arb_value_usd: arb,
  volume_usd: vol,
  wash_volume_usd: 0,
  arb_count: arbs,
  unique_searchers: 1,
  pool_count: 1,
  dex_count: 1,
  arb_count_by_legs: { two: arbs, three: 0, four_plus: 0 },
  arb_value_usd_by_profit_mint: { sol: arb, stablecoin: 0 },
  coingecko_coin_id: coin,
  token_type: type,
  copy_of: coin ? null : { coingecko_coin_id: "bonk", name: "Bonk", symbol: "BONK", holders: 20 },
});

describe("atlas", () => {
  const ts: Tok[] = [row("A", 10, 1000), row("B", 0, 5000, 0), row("C", 1, 100000), row("D", 50, 2000)].map(tok);
  it("recomputes leakage and its stratum from the unrounded sums", () => {
    expect(ts[0].l).toBe(10);
    expect(ts[0].b).toBe(4);
    expect(ts[1].b).toBe(-1);
    expect(ts[2].l).toBeCloseTo(0.01);
    expect(ts[2].b).toBe(1);
  });
  it("totals a window", () => {
    const s = stats(ts);
    expect(s).toMatchObject({ tokens: 4, arbitraged: 3, arbs: 3, arbValue: 61, volume: 108000, zero: 1, bands: [0, 1, 0, 0, 2] });
    expect(s.medianArbitraged).toBe(10);
    expect(median([1, 2, 3, 4])).toBe(2.5);
  });
  it("adds up the ranking by type, highest arb value first", () => {
    const all = [...ts, tok(row("E", 100, 1000, 1, null, "launchpad")), tok(row("F", 39, 1000, 1, null, "launchpad")), tok(row("G", 0, 500, 0, "coin", "rwa"))];
    const rows = byType(all);
    expect(rows.map((r) => r.type)).toEqual(["launchpad", "meme", "rwa"]);
    expect(rows[0]).toEqual({ type: "launchpad", tokens: 2, volume: 2000, arb: 139, share: 0.695, leak: 69.5 });
    expect(rows[1]).toMatchObject({ tokens: 4, arb: 61, share: 0.305 });
    expect(rows[2]).toMatchObject({ tokens: 1, share: 0, leak: 0 });
    expect(byType([])).toEqual([]);
    expect(byType([ts[1]])[0].share).toBe(0);
  });
  it("ranks only arbitraged tokens, ties on the mint", () => {
    expect(top(ts, "leakage").map((t) => t.m)).toEqual(["D", "A", "C"]);
    expect(top(ts, "arb").map((t) => t.m)).toEqual(["D", "A", "C"]);
    expect(pageMints([ts])).toEqual(["A", "C", "D"]);
    expect(standing(ts, "A")).toMatchObject({ rank: 2, arbitraged: 3, ranked: 4 });
    expect(standing(ts, "B").rank).toBeNull();
  });
  it("merges buckets into fewer bars and keeps their sum", () => {
    const five = [1, 2, 3, 4, 5].map((t): [number, number, number] => [t, t * 10, t]);
    expect(merged(five, 5)).toEqual(five);
    expect(merged(five, 3)).toEqual([[1, 30, 3], [3, 70, 7], [5, 50, 5]]);
    expect(merged([], 3)).toEqual([]);
  });
  it("names only tokens with a CoinGecko coin, and counts the rest", () => {
    const all = [...ts, tok(row("COPY", 900, 9000, 1, null))];
    expect(all[4].copy).toEqual(["Bonk", 20]);
    expect(top(all, "arb").map((t) => t.m)).toEqual(["D", "A", "C"]);
    expect(pageMints([all])).toEqual(["A", "C", "D"]);
    expect(standing(all, "COPY").rank).toBe(1);
    expect(stats(all).tokens).toBe(5);
  });
});
