import type { Schemas } from "@/lib/atlasApi";
import { exact, int } from "../../format";

// What the arbs page works out from the API's answers. Pure, shared by its server and client parts.

/// One column: start and end time, arbs, dollars, and the first of the two parts they split into.
export type Column = [start: string, end: string, arbs: number, value: number, first: number];
/// How a series names and colours the whole and its two parts.
export interface Parts {
  whole: string;
  first: string;
  rest: string;
  colors: [string, string];
}

export const columns = (series: readonly Schemas["ArbTimePoint"][], end: string): Column[] =>
  series.map((p, i) => [p.bucket_start_time, series[i + 1]?.bucket_start_time ?? end, p.arb_count, p.arb_value_usd, p.backrun_value_usd]);

type LandingPoint = Schemas["ArbLandingResponse"]["series"][number];
/// The landing series as columns of dollars, split by what `of` gives for a bucket.
export const landingColumns = (series: readonly LandingPoint[], end: string, of: (p: LandingPoint) => [first: number, rest: number]): Column[] =>
  series.map((p, i) => {
    const [first, rest] = of(p);
    return [p.start_time, series[i + 1]?.start_time ?? end, p.tipped.arb_count + p.untipped.arb_count, first + rest, first];
  });

/// `v` as a percent of `total`, 0 when there is nothing to share.
export const share = (v: number, total: number): number => (total > 0 ? (v / total) * 100 : 0);

/// The searchers grouped by how many of their arbs have a recorded Jito tip, with the value they hold.
export function tipHabits(searchers: readonly { tipped_arb_share: number; arb_value_usd: number }[]) {
  const bands: [label: string, holds: (s: number) => boolean][] = [
    ["None", (s) => s === 0],
    ["Under 10%", (s) => s > 0 && s < 10],
    ["10% to 90%", (s) => s >= 10 && s <= 90],
    ["Over 90%", (s) => s > 90 && s < 100],
    ["All", (s) => s >= 100],
  ];
  return bands.map(([label, holds]) => {
    const of = searchers.filter((s) => holds(s.tipped_arb_share));
    return { label, count: of.length, value: of.reduce((v, s) => v + s.arb_value_usd, 0) };
  });
}

/// How many of the searchers, largest first, it takes to reach half of all arb value: null when the
/// listed ones do not.
export function toHalf(searchers: readonly { arb_value_share: number }[]): number | null {
  let sum = 0;
  const i = searchers.findIndex((s) => (sum += s.arb_value_share) >= 50);
  return i < 0 ? null : i + 1;
}

/// Adds neighbouring columns up until at most `max` are left, so that each stays wide enough to see.
export function group(cols: readonly Column[], max: number): Column[] {
  const k = Math.ceil(cols.length / Math.max(1, max));
  if (k <= 1) return [...cols];
  const out: Column[] = [];
  for (let i = 0; i < cols.length; i += k) {
    const g = cols.slice(i, i + k);
    const sum = (f: 2 | 3 | 4) => g.reduce((s, c) => s + c[f], 0);
    out.push([g[0][0], g[g.length - 1][1], sum(2), sum(3), sum(4)]);
  }
  return out;
}

const edge = (v: number) => (v < 1 ? exact(v) : `$${int(v)}`);
export const sizeLabel = (b: { min_usd: number; max_usd: number | null }): string =>
  b.max_usd == null ? `${edge(b.min_usd)} and up` : b.min_usd === 0 ? `Under ${edge(b.max_usd)}` : `${edge(b.min_usd)} to ${edge(b.max_usd)}`;
/// What the App column says of a trade that paid no listed app, from the API's `trigger_route`.
export const noApp = (route: string | null): string =>
  route == null ? "Not identified" : route === "direct" ? "None, direct to DEX" : route === "unlisted" ? "Unlisted program" : `Via ${route}`;
export const distanceLabel = (b: { min: number; max: number | null }): string =>
  b.max == null ? `Over ${b.min - 1}` : b.min === b.max ? (b.min === 1 ? "Next one" : int(b.min)) : `${b.min} to ${b.max}`;

export const costLabel = (b: { from_percent: number; to_percent: number | null }): string =>
  b.to_percent == null ? `${b.from_percent}% and up` : b.from_percent === 0 ? `Under ${b.to_percent}%` : `${b.from_percent}% to ${b.to_percent}%`;

/// What a transaction is recorded to have paid: a fee under a cent still reads as one.
export const paid = (usd: number): string => (usd < 0.01 ? "<$0.01" : exact(usd));

type TokenClass = Schemas["TokenClassArbs"]["class"];
/// Each class of token as the panel names it, with a note where the name alone can mislead.
export const CLASS: Record<TokenClass, [name: string, note?: string]> = {
  long_tail: ["Long tail"],
  base_only: ["SOL and stablecoins only", "No other token traded"],
  wrapped: ["Wrapped tokens", "Bridged and crypto-backed included"],
  tokenized_asset: ["Tokenized stocks and assets"],
  top_market_cap: ["Top 200 by market cap"],
  stablecoin: ["Stablecoins", "Other than USDC, USDT, USD1 and USDS"],
  liquid_staking: ["Staked SOL and liquid staking"],
  unclassified: ["Unclassified", "CoinGecko did not answer for these"],
};

/// Every arb of the window by class: the whole's value, and each class's share of it (percent) and
/// leakage per $1,000, `null` where its volume is not recorded.
export function classShares(classes: readonly Schemas["TokenClassArbs"][]) {
  const total = classes.reduce((s, c) => s + c.arb_value_usd, 0);
  const rows = classes.map((c) => ({
    ...c,
    share: total > 0 ? (c.arb_value_usd / total) * 100 : 0,
    leakage: c.volume_usd ? (c.arb_value_usd / c.volume_usd) * 1000 : null,
  }));
  return { total, rows };
}
