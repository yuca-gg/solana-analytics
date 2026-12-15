import "server-only";
import type { TimeWindow } from "./windows";
import type { components, operations } from "./api";

// Client for the Long Tail MEV Atlas API. The contract, and the source of
// ./api.d.ts (`npm run api:types`), is ../api/openapi.yaml. Server only: ATLAS_API_KEY never reaches
// the browser.
//
// ATLAS_API_URL is the host serving the API (e.g. https://atlas.example); the contract's base path
// /public/v1 is added here. ATLAS_API_KEY is optional; without it the API allows 30 requests a minute.

export type Schemas = components["schemas"];
export type MetaResponse = Schemas["MetaResponse"];
export type TokenListResponse = Schemas["TokenListResponse"];
export type RankedToken = Schemas["RankedToken"];
export type TokenDetailResponse = Schemas["TokenDetailResponse"];
export type Pool = Schemas["Pool"];
export type TokenSeriesResponse = Schemas["TokenSeriesResponse"];
export type TokenArbsResponse = Schemas["TokenArbsResponse"];
export type Arb = Schemas["Arb"];
export type SchedulerListResponse = Schemas["SchedulerListResponse"];
export type Scheduler = Schemas["Scheduler"];
export type AppListResponse = Schemas["AppListResponse"];
export type App = Schemas["App"];
export type TopArbsResponse = Schemas["TopArbsResponse"];
export type TopArb = Schemas["TopArb"];
export type ArbSummaryResponse = Schemas["ArbSummaryResponse"];
export type ArbFeedResponse = Schemas["ArbFeedResponse"];
export type MarketsResponse = Schemas["MarketsResponse"];
export type ArbLandingResponse = Schemas["ArbLandingResponse"];
export type ArbDetailResponse = Schemas["ArbDetailResponse"];
export type SearcherListResponse = Schemas["SearcherListResponse"];
export type ValidatorListResponse = Schemas["ValidatorListResponse"];
export type ErrorCode = Schemas["Error"]["error"]["code"];
export type TokenSort = NonNullable<NonNullable<operations["listTokens"]["parameters"]["query"]>["sort"]>;

const BASE_PATH = "/public/v1";

/// A non-2xx answer, or status 0 when the API could not be reached. `code` is the contract's error code, or null when the body was not in the
/// contract's error shape (a proxy in front of the API answered, say).
export class AtlasApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: ErrorCode | null,
    message: string,
    /// Seconds to wait, from Retry-After on 429 and 503.
    readonly retryAfter: number | null = null,
  ) {
    super(message);
  }
}

/// Whether the live API is configured. Without ATLAS_API_URL the screens say "not connected".
export const configured = (): boolean => !!process.env.ATLAS_API_URL;

function isErrorBody(b: unknown): b is Schemas["Error"] {
  const e = (b as { error?: { code?: unknown; message?: unknown } } | null)?.error;
  return typeof e?.code === "string" && typeof e.message === "string";
}

async function get<T>(path: string, query: Record<string, string | number | undefined> = {}): Promise<T> {
  const root = process.env.ATLAS_API_URL;
  if (!root) throw new Error("ATLAS_API_URL is not set.");
  const url = new URL(`${root.replace(/\/+$/, "")}${BASE_PATH}${path}`);
  for (const [k, v] of Object.entries(query)) if (v !== undefined) url.searchParams.set(k, String(v));
  const key = process.env.ATLAS_API_KEY;
  const res = await fetch(url, { headers: { accept: "application/json", ...(key ? { "x-api-key": key } : {}) } }).catch((e: unknown) => {
    throw new AtlasApiError(0, null, `Could not reach the Atlas API at ${url.host}: ${(e as Error).message}`);
  });
  if (res.ok) return (await res.json()) as T;
  const body: unknown = await res.json().catch(() => null);
  const retry = Number(res.headers.get("retry-after"));
  const retryAfter = Number.isFinite(retry) && retry > 0 ? retry : null;
  if (isErrorBody(body)) throw new AtlasApiError(res.status, body.error.code, body.error.message, retryAfter);
  throw new AtlasApiError(res.status, null, `The Atlas API answered ${res.status} for ${url.pathname}.`, retryAfter);
}

const mintPath = (mint: string) => `/tokens/${encodeURIComponent(mint)}`;

/// GET /meta: windows and their volume floors, bucket size, newest slot, oldest data covered.
export const getMeta = () => get<MetaResponse>("/meta");

/// GET /tokens: one page of the ranking of tokens at or above the window's volume floor.
export const listTokens = (q: { window?: TimeWindow; sort?: TokenSort; limit?: number; cursor?: string } = {}) =>
  get<TokenListResponse>("/tokens", q);

/// Every page of the ranking, in order, 100 rows a page. Throws when newer data lands between two
/// pages, since the pages would then mix two rankings.
export async function listAllTokens(window: TimeWindow): Promise<TokenListResponse[]> {
  const pages: TokenListResponse[] = [];
  let cursor: string | undefined;
  do {
    const page = await listTokens({ window, limit: 100, cursor });
    if (pages.length && page.as_of.slot !== pages[0].as_of.slot) throw new AtlasApiError(503, "unavailable", "The ranking moved to newer data while it was read.");
    pages.push(page);
    cursor = page.next_cursor ?? undefined;
  } while (cursor);
  return pages;
}

/// GET /tokens/{mint}: one token's summary and its pools.
export const getToken = (mint: string, window?: TimeWindow) => get<TokenDetailResponse>(mintPath(mint), { window });

/// GET /tokens/{mint}/series: one token's metrics per bucket, oldest first.
export const getTokenSeries = (mint: string, window?: TimeWindow) => get<TokenSeriesResponse>(`${mintPath(mint)}/series`, { window });

/// GET /tokens/{mint}/arbs: the token's latest arbs, newest first (at most 50).
export const getTokenArbs = (mint: string, limit?: number) => get<TokenArbsResponse>(`${mintPath(mint)}/arbs`, { limit });

/// GET /schedulers: long-tail arb value per block scheduler client.
export const listSchedulers = (window?: TimeWindow) => get<SchedulerListResponse>("/schedulers", { window });

/// GET /apps: long-tail volume and back-run value per trading app.
export const listApps = (window?: TimeWindow) => get<AppListResponse>("/apps", { window });

/// GET /arbs: the window's largest arbs (at most 100).
export const listTopArbs = (window?: TimeWindow, limit?: number) => get<TopArbsResponse>("/arbs", { window, limit });

/// GET /arbs/summary: totals, time series, sizes, back-run distances and searcher concentration.
export const getArbSummary = (window?: TimeWindow) => get<ArbSummaryResponse>("/arbs/summary", { window });

/// GET /arbs/feed: the latest long-tail arbs, oldest first; with a cursor, those added since.
export const getArbFeed = (cursor?: string, limit?: number) => get<ArbFeedResponse>("/arbs/feed", { cursor, limit });

/// GET /markets: pools and DEX pairs with the most arb value.
export const getMarkets = (window?: TimeWindow) => get<MarketsResponse>("/markets", { window });

/// GET /arbs/landing: the window's arbs with and without a recorded Jito tip.
export const getArbLanding = (window?: TimeWindow) => get<ArbLandingResponse>("/arbs/landing", { window });

/// GET /arbs/{slot}/{signature}: one long-tail arb, swap by swap.
export const getArb = (slot: string, signature: string) => get<ArbDetailResponse>(`/arbs/${encodeURIComponent(slot)}/${encodeURIComponent(signature)}`);

/// GET /searchers: the 100 largest searchers and the 50 largest programs.
export const listSearchers = (window?: TimeWindow) => get<SearcherListResponse>("/searchers", { window });

/// GET /validators: long-tail arb value per block leader.
export const listValidators = (window?: TimeWindow) => get<ValidatorListResponse>("/validators", { window });
