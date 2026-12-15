import { describe, expect, it } from "vitest";
import { type Column, classShares, columns, costLabel, distanceLabel, group, landingColumns, noApp, sizeLabel, tipHabits, toHalf } from "./calc";

describe("arbs page figures", () => {
  it("ends each column where the next starts, and the last at the window's end", () => {
    const p = (t: string) => ({ bucket_start_slot: 0, bucket_start_time: t, arb_count: 1, arb_value_usd: 2, backrun_value_usd: 1 });
    expect(columns([p("a"), p("b")], "end")).toEqual([["a", "b", 1, 2, 1], ["b", "end", 1, 2, 1]]);
  });
  it("groups columns without losing any", () => {
    const cols = Array.from({ length: 7 }, (_, i): Column => [`${i}`, `${i + 1}`, 1, 10, 4]);
    expect(group(cols, 7)).toEqual(cols);
    expect(group(cols, 3)).toEqual([["0", "3", 3, 30, 12], ["3", "6", 3, 30, 12], ["6", "7", 1, 10, 4]]);
  });
  it("names the bands", () => {
    expect([{ min_usd: 0, max_usd: 0.01 }, { min_usd: 0.1, max_usd: 1 }, { min_usd: 1000, max_usd: null }].map(sizeLabel)).toEqual(["Under $0.01", "$0.10 to $1", "$1,000 and up"]);
    expect([{ from_percent: 0, to_percent: 1 }, { from_percent: 1, to_percent: 5 }, { from_percent: 100, to_percent: null }].map(costLabel)).toEqual(["Under 1%", "1% to 5%", "100% and up"]);
    expect([{ min: 1, max: 1 }, { min: 2, max: 3 }, { min: 51, max: null }].map(distanceLabel)).toEqual(["Next one", "2 to 3", "Over 50"]);
  });
  it("says how a trade without an app reached the DEXes", () => {
    expect(["Jupiter", "direct", "unlisted", null].map(noApp)).toEqual(["Via Jupiter", "None, direct to DEX", "Unlisted program", "Not identified"]);
  });
  it("shares all arb value out by class, with no leakage where volume is not recorded", () => {
    const { total, rows } = classShares([
      { class: "long_tail", arb_count: 3, arb_value_usd: 30, volume_usd: 60_000 },
      { class: "base_only", arb_count: 1, arb_value_usd: 10, volume_usd: null },
    ]);
    expect(total).toBe(40);
    expect(rows.map((r) => [r.share, r.leakage])).toEqual([[75, 0.5], [25, null]]);
    expect(classShares([{ class: "long_tail", arb_count: 0, arb_value_usd: 0, volume_usd: 0 }]).rows[0]).toMatchObject({ share: 0, leakage: null });
  });
  it("splits the landing series into the parts asked for", () => {
    const p = { start_time: "a", tipped: { arb_count: 3, arb_value_usd: 2 }, untipped: { arb_count: 1, arb_value_usd: 8 }, jito_tips_usd: 1.5, priority_fees_usd: 0.5 };
    expect(landingColumns([p], "end", (x) => [x.tipped.arb_value_usd, x.untipped.arb_value_usd])).toEqual([["a", "end", 4, 10, 2]]);
    expect(landingColumns([p], "end", (x) => [x.priority_fees_usd, x.jito_tips_usd])).toEqual([["a", "end", 4, 2, 0.5]]);
  });
  it("puts each searcher in one tip group, the edges included", () => {
    const of = tipHabits([0, 0.01, 10, 90, 90.01, 99.99, 100].map((tipped_arb_share) => ({ tipped_arb_share, arb_value_usd: 1 })));
    expect(of.map((h) => h.count)).toEqual([1, 1, 2, 2, 1]);
    expect(of.reduce((s, h) => s + h.value, 0)).toBe(7);
  });
  it("counts the searchers it takes to reach half of the value", () => {
    const of = (...xs: number[]) => toHalf(xs.map((arb_value_share) => ({ arb_value_share })));
    expect([of(30, 20, 10), of(60), of(20, 20), of()]).toEqual([2, 1, null, null]);
  });
});
