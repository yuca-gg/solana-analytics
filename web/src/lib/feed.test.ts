import { describe, expect, it } from "vitest";
import { type FeedRow, type Play, POLL_MS, ROWS, add, advance, due, follow, isLive, label, replay, rows } from "./feed";

const T0 = Date.parse("2026-12-08T17:40:00Z");
/// An arb `slots` after the first, five slots a second.
const arb = (slots: number, id = `s${slots}`): FeedRow => ({
  signature: id,
  slot: 1000 + slots,
  time: new Date(T0 + Math.floor(slots / 5) * 1000).toISOString(),
  mint: "m",
  profit_usd: 1,
  trigger_distance: null,
  app: null,
  route: [],
  trigger: null,
  token: null,
  page: false,
});
const many = (n: number, step = 5, from = 0) => Array.from({ length: n }, (_, i) => arb(from + i * step));
/// Ticks every 100 ms for `ms`.
function run(p: Play, from: number, ms: number, running = true): Play {
  for (let t = from; t <= from + ms; t += 100) p = advance(p, t, running);
  return p;
}

describe("replay", () => {
  it("opens filled and goes on at the pace the arbs landed", () => {
    let p = replay(many(100)); // one a second
    expect(rows(p)).toHaveLength(ROWS);
    expect(rows(p)[0].signature).toBe("s145"); // newest first
    p = run(p, 0, 10_000);
    expect(due(p)).toBe(ROWS + 10);
  });
  it("keeps slot spacing inside a second, and each arb within its own second", () => {
    const { at } = replay([arb(0), arb(2), arb(2, "same"), arb(4), arb(60)]);
    expect(at.map((a) => a - T0)).toEqual([0, 420, 420, 840, 12_600]);
  });
  it("holds no more than the cap", () => {
    expect(rows(run(replay(many(200, 1)), 0, 20_000)).length).toBe(ROWS);
  });
  it("starts again after the last arb", () => {
    const p = replay(many(40));
    const end = run(p, 0, 21_000);
    expect(due(end)).toBe(40);
    const again = run(end, 21_100, 4500);
    expect(due(again)).toBeLessThan(40);
    expect(again.t).toBeGreaterThanOrEqual(p.t);
  });
  it("opens a short file part way, and survives an empty one", () => {
    expect(due(replay(many(4)))).toBe(2);
    expect(rows(advance(advance(replay([]), 0, true), 1000, true))).toEqual([]);
  });
});

describe("pause and hidden tab", () => {
  it("resumes where it paused", () => {
    const a = run(replay(many(100)), 0, 5000);
    const held = run(a, 5100, 60_000, false);
    expect(held.t).toBe(a.t);
    expect(advance(held, 65_200, true).t - a.t).toBeLessThanOrEqual(200);
  });
  it("does not catch up on the time a tab was hidden", () => {
    const a = run(replay(many(1000)), 0, 5000);
    expect(due(advance(a, 5000 + 600_000, true)) - due(a)).toBeLessThanOrEqual(1);
  });
});

describe("live", () => {
  it("shows a burst one arb a second, and the next one behind it", () => {
    let p = advance(add(follow(many(50)), many(4, 1, 1000)), 0, true);
    const seen: number[] = [];
    for (let t = 100; t <= 6500; t += 100) {
      if (t === POLL_MS) p = add(p, many(2, 1, 2000));
      const n = due(p);
      p = advance(p, t, true);
      if (due(p) > n) seen.push(t);
      expect(due(p) - n).toBeLessThanOrEqual(1);
    }
    expect(seen).toEqual([1000, 2000, 3000, 4000, 5000, 6000]);
  });
  it("matches arbs by signature", () => {
    const p = follow(many(30));
    expect(add(p, many(30))).toBe(p);
    expect(add(p, [arb(145), arb(900)]).arbs).toHaveLength(31);
  });
  it("keeps the newest arbs, and only so many, while paused", () => {
    let p = advance(follow(many(30)), 0, true);
    for (let i = 0; i < 50; i++) p = advance(add(p, many(3, 1, 1000 + i * 3)), i * POLL_MS, false);
    expect(due(p)).toBe(ROWS); // nothing showed
    expect(p.arbs.length).toBeLessThanOrEqual(2 * ROWS);
    p = run(p, 50 * POLL_MS, 8100);
    expect(rows(p)[0].signature).toBe("s1149");
    expect(rows(p)).toHaveLength(ROWS);
  });
});

describe("label", () => {
  const live = follow(many(5));
  it("says Live only with a live source and a last block under 60 s old", () => {
    expect(label(live, "live", 1400)).toEqual(["Live", "Last block 1 s ago"]);
    expect(label(live, "live", 59_999)[0]).toBe("Live");
    expect(label(live, "live", 60_000)).toEqual(["Stopped", "No new block for 1 minute"]);
    expect(label(live, "live", NaN)[0]).not.toBe("Live");
    expect(isLive("live", 6 * 86_400_000)).toBe(false);
    expect(isLive("snapshot", 0)).toBe(false);
  });
  it("a replay gives its date and time, never Live, even when the source is fresh", () => {
    expect(label(replay(many(60)), "live", 0)).toEqual(["Replay", "8 Dec 2026, 17:40:29 UTC"]);
  });
});
