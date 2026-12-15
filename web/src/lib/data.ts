import "server-only";
import { cacheLife } from "next/cache";
import * as api from "./atlasApi";
import { type Candle, candles, lastBefore } from "./candles";
import { type Identity, type PoolInfo, type TokenInfo, identities, infoOf, MULTI_TOKEN_MAX, poolInfos, poolsData, tokenCandles, tokenInfo, tokensData } from "./coingecko";
import { type DataSource, dataSource } from "./dataSource";
import { type ArbFeed, isLive, ROWS } from "./feed";
import { readSnapshot, snapshotMints } from "./snapshot";
import type { TimeWindow } from "./windows";

// The screens' one way to their answers: a saved snapshot or the live API, by DATA_SOURCE. `data` is
// null when the source has nothing for this view: no snapshot file, no ATLAS_API_URL, or an error answer
// (in `error`). The screen then says so and shows no figures.
export interface Loaded<T> {
  source: DataSource;
  data: T | null;
  error: api.AtlasApiError | null;
}

async function load<T>(snapshotName: string, live: () => Promise<T>): Promise<Loaded<T>> {
  const source = dataSource();
  if (source === "snapshot") return { source, data: await readSnapshot<T>(snapshotName), error: null };
  if (!api.configured()) return { source, data: null, error: null };
  try {
    return { source, data: await live(), error: null };
  } catch (e) {
    if (e instanceof api.AtlasApiError) return { source, data: null, error: e };
    throw e;
  }
}

// Snapshot files are named after the endpoint path they saved (snapshot/README.md).
export const loadMeta = () => load("meta", api.getMeta);
/// Every page of the window's ranking: the map, the lists and the token pages' standing need all of it.
export const loadRanking = (w: TimeWindow) => load(`tokens-${w}`, () => api.listAllTokens(w));
export const loadToken = (mint: string, w: TimeWindow) => load(`tokens-${mint}-${w}`, () => api.getToken(mint, w));
export const loadTokenSeries = (mint: string, w: TimeWindow) => load(`tokens-${mint}-series-${w}`, () => api.getTokenSeries(mint, w));
export const loadTokenArbs = (mint: string) => load(`tokens-${mint}-arbs`, () => api.getTokenArbs(mint, 25));
export const loadSchedulers = (w: TimeWindow) => load(`schedulers-${w}`, () => api.listSchedulers(w));
export const loadApps = (w: TimeWindow) => load(`apps-${w}`, () => api.listApps(w));
export const loadTopArbs = (w: TimeWindow) => load(`arbs-${w}`, () => api.listTopArbs(w, 100));
export const loadArbSummary = (w: TimeWindow) => load(`arbs-summary-${w}`, () => api.getArbSummary(w));
export const loadMarkets = (w: TimeWindow) => load(`markets-${w}`, () => api.getMarkets(w));
export const loadLanding = (w: TimeWindow) => load(`landing-${w}`, () => api.getArbLanding(w));
export const loadSearchers = (w: TimeWindow) => load(`searchers-${w}`, () => api.listSearchers(w));
export const loadValidators = (w: TimeWindow) => load(`validators-${w}`, () => api.listValidators(w));

let snapshotArbs: Promise<Map<string, api.ArbDetailResponse>> | null = null;

/// One arb, swap by swap. A snapshot holds the arbs of its `arbs-<window>` files only: `data` is null
/// for any other.
export async function loadArbDetail(slot: string, signature: string): Promise<Loaded<api.ArbDetailResponse>> {
  if (dataSource() !== "snapshot") return load("", () => api.getArb(slot, signature));
  snapshotArbs ??= readSnapshot<api.ArbDetailResponse[]>("arb-details").then((all) => new Map((all ?? []).map((a) => [a.arb.signature, a])));
  const found = (await snapshotArbs).get(signature);
  return { source: "snapshot", data: String(found?.arb.slot) === slot ? (found ?? null) : null, error: null };
}

/// The mints that have a token page: in snapshot mode those it saved, live every mint (null).
export const tokenPages = async (): Promise<string[] | null> => (dataSource() === "snapshot" ? snapshotMints() : null);

export interface Identities {
  byMint: Map<string, Identity>;
  /// When CoinGecko answered, or null when it was not asked (no key in live mode, no snapshot file).
  fetchedAt: string | null;
}

let snapshotIds: Promise<Identities> | null = null;

/// CoinGecko's names, symbols, logos and market data for `mints`. A mint CoinGecko does not list
/// has no entry, and the pages show its mint instead.
export async function loadIdentities(mints: readonly string[]): Promise<Identities> {
  if (dataSource() === "snapshot") {
    snapshotIds ??= readSnapshot<{ fetched_at: string; answers: unknown[] }>("coingecko-tokens").then((s) => ({
      byMint: identities(s?.answers ?? []),
      fetchedAt: s?.fetched_at ?? null,
    }));
    return snapshotIds;
  }
  if (!process.env.COINGECKO_API_KEY) return { byMint: new Map(), fetchedAt: null };
  return { byMint: identities(await batched(mints, cgBatch)), fetchedAt: new Date().toISOString() };
}

/// The answers of a multi-address call for all of `addresses`, a few calls at a time. A failed batch
/// only leaves its addresses unnamed.
async function batched(addresses: readonly string[], call: (csv: string) => Promise<unknown>): Promise<unknown[]> {
  const sorted = [...new Set(addresses)].sort();
  const batches: string[][] = [];
  for (let i = 0; i < sorted.length; i += MULTI_TOKEN_MAX) batches.push(sorted.slice(i, i + MULTI_TOKEN_MAX));
  const answers: unknown[] = [];
  for (let i = 0; i < batches.length; i += 8) answers.push(...(await Promise.all(batches.slice(i, i + 8).map((b) => call(b.join(",")).catch(() => null)))));
  return answers.filter((a) => a != null);
}

let snapshotPools: Promise<Map<string, PoolInfo>> | null = null;

/// CoinGecko's name and liquidity for `pools`, by address. One it does not track has no entry, and
/// the pages show its address instead.
export async function loadPools(pools: readonly string[]): Promise<Map<string, PoolInfo>> {
  if (dataSource() === "snapshot") return (snapshotPools ??= readSnapshot<{ answers: unknown[] }>("coingecko-pools").then((s) => poolInfos(s?.answers ?? [])));
  return process.env.COINGECKO_API_KEY ? poolInfos(await batched(pools, cgPools)) : new Map();
}

/// CoinGecko's holders and launchpad history of one token.
export async function loadTokenInfo(mint: string): Promise<TokenInfo> {
  if (dataSource() === "snapshot") return infoOf(await readSnapshot(`coingecko-info-${mint}`));
  return infoOf(process.env.COINGECKO_API_KEY ? await cgInfo(mint).catch(() => null) : null);
}

/// The feed's tokens by mint, each with when to ask again. A live feed asks every two seconds, and
/// only a mint not seen before may cost a CoinGecko call.
// shortcut: entries are never dropped (about 200 bytes each), evict when one server runs for months.
const feedIds = new Map<string, { id: Identity | null; until: number }>();

async function feedIdentities(mints: readonly string[]): Promise<(mint: string) => Identity | null> {
  const now = Date.now();
  const ask = mints.filter((m) => (feedIds.get(m)?.until ?? 0) <= now);
  if (ask.length) {
    const { byMint } = await loadIdentities(ask);
    // A mint with no answer is asked again after ten minutes: CoinGecko lists new tokens all day.
    for (const m of ask) feedIds.set(m, { id: byMint.get(m) ?? null, until: now + (byMint.has(m) ? 86_400_000 : 600_000) });
  }
  return (m) => feedIds.get(m)?.id ?? null;
}

/// The arb feed for the browser: with a cursor, the arbs added since; without, the latest rows of a
/// live feed, or every arb of a saved one (a snapshot, or an API that does not follow the chain).
export async function loadArbFeed(cursor: string | null): Promise<Loaded<ArbFeed>> {
  const { source, data, error } = await load("arbs-feed", () => api.getArbFeed(cursor ?? undefined, cursor ? ROWS : 2000));
  if (!data) return { source, data: null, error };
  const age_ms = Date.now() - Date.parse(data.as_of.time);
  const arbs = isLive(source, age_ms) ? data.arbs.slice(-ROWS) : data.arbs;
  const [id, pages] = await Promise.all([feedIdentities([...new Set(arbs.map((a) => a.mint))]), tokenPages()]);
  const paged = pages && new Set(pages);
  return {
    source,
    error: null,
    data: {
      as_of: data.as_of,
      age_ms,
      next_cursor: data.next_cursor,
      arbs: arbs.map((a) => {
        const i = id(a.mint);
        return {
          signature: a.signature,
          slot: a.slot,
          time: a.time,
          mint: a.mint,
          profit_usd: a.profit_usd,
          trigger_distance: a.trigger_distance,
          app: a.app,
          route: a.route.map((h) => h.dex),
          trigger: a.trigger && { side: a.trigger.side, value_usd: a.trigger.value_usd },
          token: i && [i.name, i.symbol, i.image],
          page: !paged || paged.has(a.mint),
        };
      }),
    },
  };
}

/// One multi-token call, cached for a day: names and logos rarely change, and a live page needs
/// hundreds of calls to name every ranked token.
async function cgBatch(csv: string): Promise<unknown> {
  "use cache";
  cacheLife("days");
  return tokensData(csv.split(","));
}

/// One multi-pool call. Liquidity moves, names do not: an hour keeps it fresh enough.
async function cgPools(csv: string): Promise<unknown> {
  "use cache";
  cacheLife("hours");
  return poolsData(csv.split(","));
}

async function cgInfo(mint: string): Promise<unknown> {
  "use cache";
  cacheLife("hours");
  return tokenInfo(mint);
}

/// A token's CoinGecko price candles inside a window, oldest first: empty when CoinGecko has none,
/// null when it was not asked or did not answer.
export async function loadCandles(mint: string, w: TimeWindow, window: { start_time: string; end_time: string }): Promise<Candle[] | null> {
  const answer =
    dataSource() === "snapshot"
      ? await readSnapshot<unknown>(`coingecko-ohlcv-${mint}-${w}`)
      : process.env.COINGECKO_API_KEY
        ? await cgCandles(mint, w, lastBefore(w, window.end_time)).catch(() => null)
        : null;
  return answer == null ? null : candles(answer, w, window.start_time, window.end_time);
}

/// One candles call, cached for a day: the key moves on with the window's end, a candle at a time.
async function cgCandles(mint: string, w: TimeWindow, before: number): Promise<unknown> {
  "use cache";
  cacheLife("days");
  return tokenCandles(mint, w, before);
}
