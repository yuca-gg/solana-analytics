import { describe, expect, it } from "vitest";
import { type App, summarize } from "./apps";

const app = (name: string, volume: number, vShare: number, value: number, bShare: number, rate: number | null): App => ({
  app: name,
  trades: 10,
  volume_usd: volume,
  volume_share: vShare,
  backrun_count: 2,
  backrun_value_usd: value,
  backrun_value_share: bShare,
  leakage_rate: rate,
  top_tokens: [],
});

describe("summarize", () => {
  const s = summarize([app("A", 9000, 90, 9, 45, 1), app("B", 950, 9.5, 10.5, 52.5, 11.0526), app("C", 100, 1, 0.5, 2.5, null), app("D", 10, 0.1, 0, 0, 50)]);

  it("weighs the overall rate by volume, apps without a rate included", () => {
    expect(s).toMatchObject({ volume: 10060, value: 20, backruns: 8, trades: 40 });
    expect(s.rate).toBeCloseTo(1.988, 3);
    expect(summarize([]).rate).toBeNull();
  });
  it("charts an app that reaches the minimum share of volume", () => {
    expect(s.charted.map((a) => a.app)).toEqual(["A", "B", "C"]);
  });
  it("ranks only charted apps by rate and keeps those without one apart", () => {
    expect(s.rated.map((a) => a.app)).toEqual(["B", "A"]);
    expect(s.unrated.map((a) => a.app)).toEqual(["C"]);
  });
});
