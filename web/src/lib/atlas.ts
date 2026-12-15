import type { RankedToken } from "./atlasApi";

// The figures the Atlas derives from the API's ranking rows: per-token leakage and stratum, the
// window's headline totals, the top lists, and which tokens get a page. Pure functions with no
// imports at run time, so `scripts/snapshot.mts` picks the same token pages the app links to.

/// Leakage strata edges, USD per $1,000: under $0.01, $0.01 to $0.10, $0.10 to $1, $1 to $10, $10 and up.
export const EDGES = [0.01, 0.1, 1, 10] as const;

/// One token in one window, in the compact shape the client components take. `l` is leakage
/// recomputed from the row's arb value and volume, as the API defines it (its `leakage_rate` is
/// rounded to 2 decimals, which flattens most of the long tail to 0.00). `b` is the stratum, 0 to 4,
/// or -1 when no arb was recorded. `cg` is whether CoinGecko has a coin for the mint: the top lists
/// and the map's labels only name those.
export interface Tok {
  m: string;
  v: number;
  a: number;
  n: number;
  s: number;
  p: number;
  l: number;
  b: number;
  cg: boolean;
  copy: Copy | null;
  type: TokenType;
}

export type TokenType = RankedToken["token_type"];
/// The token types as the pages name them, in the order the API tries CoinGecko's categories.
export const TYPE_NAMES: Record<TokenType, string> = {
  meme: "Memecoin",
  rwa: "Real-world asset",
  ai: "AI",
  depin: "DePIN",
  gaming: "Gaming and NFT",
  defi: "DeFi",
  launchpad: "Launchpad token",
  other: "Other",
};

/// A mint with the name and symbol of a coin CoinGecko lists, but no coin there itself: its name, and
/// how many wallets hold it when that is known.
export type Copy = [name: string, holders: number | null];

/// A token's CoinGecko name, symbol and logo URL, as the client components take them.
export type Ident = [name: string, symbol: string, image: string | null];
/// A token as the map takes it: mint, non-wash volume in whole dollars, arb value, arbs, searchers and,
/// when it has them, name and symbol. Only one with a `Copy` has an eighth field, its holders. Thousands of these
/// go in the page, so each is a bare tuple.
export type MapTok = [m: string, v: number, a: number, n: number, s: number, name?: string, symbol?: string, copyHolders?: number | null];

/// The mints an arb's profit can be taken in that the pages name, with their decimals.
export const PROFIT_MINTS: Record<string, [symbol: string, decimals: number]> = {
  So11111111111111111111111111111111111111112: ["SOL", 9],
  EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v: ["USDC", 6],
  Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB: ["USDT", 6],
};

export const bandOf = (l: number): number => EDGES.reduce((n, e) => n + (l >= e ? 1 : 0), 0);

export function tok(r: RankedToken): Tok {
  const l = r.volume_usd > 0 ? (r.arb_value_usd / r.volume_usd) * 1000 : 0;
  return { m: r.mint, v: r.volume_usd, a: r.arb_value_usd, n: r.arb_count, s: r.unique_searchers, p: r.pool_count, l, b: r.arb_value_usd > 0 ? bandOf(l) : -1, cg: r.coingecko_coin_id != null, copy: r.copy_of ? [r.copy_of.name, r.copy_of.holders] : null, type: r.token_type };
}

/// Every row of a paged ranking, in page order.
export const rowsOf = (pages: readonly { tokens: RankedToken[] }[]): RankedToken[] => pages.flatMap((p) => p.tokens);

export function median(xs: readonly number[]): number | null {
  if (xs.length === 0) return null;
  const s = [...xs].sort((a, b) => a - b);
  const h = s.length >> 1;
  return s.length % 2 ? s[h] : (s[h - 1] + s[h]) / 2;
}

export interface WindowStats {
  /// Tokens above the floor, and how many of them were arbitraged.
  tokens: number;
  arbitraged: number;
  arbs: number;
  arbValue: number;
  volume: number;
  /// Arb value over volume across every token, per $1,000.
  overallLeak: number;
  /// Median leakage among the arbitraged tokens.
  medianArbitraged: number | null;
  /// Tokens per stratum, 0 to 4, and with no arb.
  bands: number[];
  zero: number;
}

export function stats(ts: readonly Tok[]): WindowStats {
  const arbed = ts.filter((t) => t.b >= 0);
  const arbValue = ts.reduce((s, t) => s + t.a, 0);
  const volume = ts.reduce((s, t) => s + t.v, 0);
  const bands = [0, 0, 0, 0, 0];
  for (const t of arbed) bands[t.b]++;
  return {
    tokens: ts.length,
    arbitraged: arbed.length,
    arbs: ts.reduce((s, t) => s + t.n, 0),
    arbValue,
    volume,
    overallLeak: volume > 0 ? (arbValue / volume) * 1000 : 0,
    medianArbitraged: median(arbed.map((t) => t.l)),
    bands,
    zero: ts.length - arbed.length,
  };
}

export interface TypeRow {
  type: TokenType;
  tokens: number;
  volume: number;
  arb: number;
  /// Part of the window's arb value, 0 to 1.
  share: number;
  /// The type's whole arb value over its whole volume, per $1,000.
  leak: number;
}

/// The ranking added up by token type, highest arb value first. A type with no token has no row.
export function byType(ts: readonly Tok[]): TypeRow[] {
  const total = stats(ts).arbValue;
  return (Object.keys(TYPE_NAMES) as TokenType[])
    .map((type) => {
      const s = stats(ts.filter((t) => t.type === type));
      return { type, tokens: s.tokens, volume: s.volume, arb: s.arbValue, share: total > 0 ? s.arbValue / total : 0, leak: s.overallLeak };
    })
    .filter((r) => r.tokens > 0)
    .sort((x, y) => y.arb - x.arb);
}

export type TopSort = "leakage" | "arb";

/// The ranking's order, descending, ties on the mint as the API breaks them.
const byMint = (x: Tok, y: Tok) => (x.m < y.m ? -1 : x.m > y.m ? 1 : 0);
export const SORT_KEY = {
  leakage: (t: Tok) => t.l,
  arb: (t: Tok) => t.a,
} as const;

/// The top `n` tokens with a CoinGecko coin. The whole ranking, with every token, is on /tokens.
export const top = (ts: readonly Tok[], sort: TopSort, n = 10): Tok[] =>
  ts.filter((t) => t.cg && t.a > 0).sort((x, y) => SORT_KEY[sort](y) - SORT_KEY[sort](x) || byMint(x, y)).slice(0, n);

/// The largest arbitraged tokens by volume with a CoinGecko coin, the map's third kind of landmark.
export const largest = (ts: readonly Tok[], n: number): Tok[] => ts.filter((t) => t.cg && t.b >= 0).sort((x, y) => y.v - x.v || byMint(x, y)).slice(0, n);

/// One bar of the arb value chart: its start (ms), arb value and the part of it from back-runs.
export type ArbBucket = [t: number, value: number, backrun: number];

/// Adds up runs of neighbouring buckets, oldest first, so that at most `max` bars are left.
export function merged(buckets: readonly ArbBucket[], max: number): ArbBucket[] {
  const k = Math.ceil(buckets.length / max);
  const out: ArbBucket[] = [];
  buckets.forEach(([t, v, b], i) => {
    if (i % k === 0) out.push([t, v, b]);
    else {
      const last = out[out.length - 1];
      last[1] += v;
      last[2] += b;
    }
  });
  return out;
}

/// The tokens a snapshot saves a page for: in each window, the ten leakiest, the ten most taken
/// from and the three largest by volume, the tokens the home page names.
export function pageMints(windows: readonly (readonly Tok[])[]): string[] {
  const out = new Set<string>();
  for (const ts of windows) for (const t of [...top(ts, "leakage"), ...top(ts, "arb"), ...largest(ts, 3)]) out.add(t.m);
  return [...out].sort();
}

/// Where a token stands among the arbitraged tokens of its window, by leakage (1 is the leakiest).
export function standing(ts: readonly Tok[], mint: string) {
  const arbed = ts.filter((t) => t.b >= 0).sort((x, y) => y.l - x.l || byMint(x, y));
  const i = arbed.findIndex((t) => t.m === mint);
  return { rank: i < 0 ? null : i + 1, arbitraged: arbed.length, ranked: ts.length, median: median(arbed.map((t) => t.l)) };
}
