import "server-only";
import { isSolanaAddress } from "../base58";
import { ohlcvPath } from "./candles";
import type { TimeWindow } from "./windows";

// CoinGecko's on-chain (GeckoTerminal) API for Solana tokens, called only on the server: the key is
// read from COINGECKO_API_KEY and never reaches the browser (`server-only` fails the build if a
// client component imports this file).
//
// Verified against the official docs on 2026-12-08:
//   Auth, Demo: https://docs.coingecko.com/v3.0.1/reference/authentication
//     root https://api.coingecko.com/api/v3, header x-cg-demo-api-key
//   Auth, Pro:  https://docs.coingecko.com/reference/authentication
//     root https://pro-api.coingecko.com/api/v3, header x-cg-pro-api-key
//   Tokens data:     GET /onchain/networks/{network}/tokens/multi/{addresses} (comma-separated, up to 30)
//     https://docs.coingecko.com/v3.0.1/reference/tokens-data-contract-addresses
//   Pools data:      GET /onchain/networks/{network}/pools/multi/{addresses} (comma-separated, up to 30)
//     https://docs.coingecko.com/reference/pools-addresses, checked 2026-12-14
//   Token info:      GET /onchain/networks/{network}/tokens/{address}/info
//     https://docs.coingecko.com/reference/token-info-contract-address, checked 2026-12-14
//   Token candles:   GET /onchain/networks/{network}/tokens/{address}/ohlcv/{timeframe} (Analyst plan and up)
//     https://docs.coingecko.com/reference/token-ohlcv-token-address, read 2026-12-12
//
// The answers are returned as parsed JSON (JSON:API envelopes); `identities` reads the fields the
// Atlas shows.

const NETWORK = "solana";
const PLANS = {
  demo: { root: "https://api.coingecko.com/api/v3", header: "x-cg-demo-api-key" },
  pro: { root: "https://pro-api.coingecko.com/api/v3", header: "x-cg-pro-api-key" },
} as const;

/// Addresses per multi-token or multi-pool call: 30 works on every plan (Analyst and up take 50).
export const MULTI_TOKEN_MAX = 30;

export class CoinGeckoError extends Error {
  constructor(
    message: string,
    readonly status?: number,
  ) {
    super(message);
  }
}

function plan() {
  // The hackathon key is on the paid Analyst plan, served from the pro root.
  const name = process.env.COINGECKO_API_PLAN ?? "pro";
  if (name !== "demo" && name !== "pro") throw new CoinGeckoError(`COINGECKO_API_PLAN must be "demo" or "pro", not "${name}".`);
  return PLANS[name];
}

function address(a: string): string {
  if (!isSolanaAddress(a)) throw new CoinGeckoError(`Not a Solana address: "${a}".`);
  return a.trim();
}

async function get(path: string): Promise<unknown> {
  const key = process.env.COINGECKO_API_KEY;
  if (!key) throw new CoinGeckoError("COINGECKO_API_KEY is not set.");
  const { root, header } = plan();
  const url = new URL(`${root}/onchain/networks/${NETWORK}${path}`);
  const res = await fetch(url, { headers: { accept: "application/json", [header]: key } });
  // The message names the path, never the key.
  if (!res.ok) throw new CoinGeckoError(`CoinGecko answered ${res.status} for ${url.pathname}.`, res.status);
  return res.json();
}

/// Name, symbol, logo and market data of up to MULTI_TOKEN_MAX tokens in one call. Mints CoinGecko
/// does not know are left out of the answer.
export function tokensData(mints: readonly string[]) {
  if (mints.length === 0 || mints.length > MULTI_TOKEN_MAX) throw new CoinGeckoError(`Pass 1 to ${MULTI_TOKEN_MAX} mints, not ${mints.length}.`);
  return get(`/tokens/multi/${mints.map(address).join(",")}`);
}

/// Name and liquidity of up to MULTI_TOKEN_MAX pools in one call. Pools CoinGecko does not track
/// are left out of the answer.
export function poolsData(pools: readonly string[]) {
  if (pools.length === 0 || pools.length > MULTI_TOKEN_MAX) throw new CoinGeckoError(`Pass 1 to ${MULTI_TOKEN_MAX} pools, not ${pools.length}.`);
  return get(`/pools/multi/${pools.map(address).join(",")}`);
}

/// A token CoinGecko does not track answers 404: its body, with no data in it, is the answer.
const or404 = (e: unknown) => {
  if (e instanceof CoinGeckoError && e.status === 404) return {};
  throw e;
};

/// A token's holders and launchpad history.
export const tokenInfo = (mint: string): Promise<unknown> => get(`/tokens/${address(mint)}/info`).catch(or404);

/// A token's price candles for a window, up to the one `before` (Unix seconds) falls in. A token
/// CoinGecko does not track answers 404, which holds no candles.
export const tokenCandles = (mint: string, w: TimeWindow, before: number): Promise<unknown> => get(ohlcvPath(address(mint), w, before)).catch(or404);

/// What the Atlas shows of a token from CoinGecko: its identity and market data.
export interface Identity {
  name: string;
  symbol: string;
  /// Logo URL, or null when CoinGecko has none (it answers a placeholder: "missing.png", "missing_large.png").
  image: string | null;
  decimals: number;
  mcap: number | null;
  fdv: number | null;
  price: number | null;
  reserve: number | null;
}

type Attributes = {
  address: string;
  name: string | null;
  symbol: string | null;
  image_url: string | null;
  decimals: number;
  market_cap_usd: string | null;
  fdv_usd: string | null;
  price_usd: string | null;
  total_reserve_in_usd: string | null;
};

const num = (s: string | null): number | null => {
  const n = s == null ? NaN : Number(s);
  return Number.isFinite(n) && n > 0 ? n : null;
};

/// The identities in multi-token answers, by mint.
export function identities(answers: readonly unknown[]): Map<string, Identity> {
  const out = new Map<string, Identity>();
  for (const a of answers)
    for (const { attributes: t } of (a as { data?: { attributes: Attributes }[] }).data ?? []) {
      if (!t.name) continue;
      const image = t.image_url && !/(^|\/)missing\w*\.png$/.test(t.image_url) ? t.image_url : null;
      out.set(t.address, { name: t.name.trim(), symbol: (t.symbol ?? "").trim(), image, decimals: t.decimals, mcap: num(t.market_cap_usd), fdv: num(t.fdv_usd), price: num(t.price_usd), reserve: num(t.total_reserve_in_usd) });
    }
  return out;
}

/// A pool as CoinGecko names it ("CLAUDIA / SOL"), with the dollars in it now.
export interface PoolInfo {
  name: string;
  reserve: number | null;
}

/// The pools in multi-pool answers, by address.
export function poolInfos(answers: readonly unknown[]): Map<string, PoolInfo> {
  type Pool = { attributes: { address: string; name: string | null; reserve_in_usd: string | null } };
  const out = new Map<string, PoolInfo>();
  for (const a of answers) for (const { attributes: p } of (a as { data?: Pool[] }).data ?? []) if (p.name) out.set(p.address, { name: p.name.trim(), reserve: num(p.reserve_in_usd) });
  return out;
}

/// What a token's page shows from its info answer; each is null when CoinGecko does not know it.
export interface TokenInfo {
  holders: number | null;
  /// Percentage of the supply in the ten largest accounts, pools included.
  top10: number | null;
  /// When the token left the launchpad it was created on.
  graduatedAt: string | null;
}

export function infoOf(answer: unknown): TokenInfo {
  type Info = { holders?: { count?: number | null; distribution_percentage?: { top_10?: string | null } | null } | null; launchpad_details?: { completed_at?: string | null } | null };
  const t = (answer as { data?: { attributes?: Info } } | null)?.data?.attributes;
  return { holders: t?.holders?.count || null, top10: num(t?.holders?.distribution_percentage?.top_10 ?? null), graduatedAt: t?.launchpad_details?.completed_at ?? null };
}
