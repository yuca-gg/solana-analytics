// Regenerates every file in web/snapshot/ from the live Long Tail MEV Atlas API and CoinGecko.
//
//   ATLAS_API_URL=https://host [ATLAS_API_KEY=...] npm run snapshot
//
// COINGECKO_API_KEY (and COINGECKO_API_PLAN) come from the environment or web/.env.local. Every file
// holds API answers exactly as they arrived (snapshot/README.md lists them). The new set is written
// to a temporary directory and replaces the old one only when every request succeeded.

import { mkdir, readdir, rename, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { pageMints, rowsOf, tok } from "../src/lib/atlas.ts";
import { lastBefore, ohlcvPath } from "../src/lib/candles.ts";

const WINDOWS = ["1h", "24h", "7d", "30d"] as const;
const ARBS_LIMIT = 25;
const FEED_LIMIT = 2000; // the API's most
const POOLS_NAMED = 10; // pools of each token page with a CoinGecko name
const CG_BATCH = 30; // addresses per CoinGecko multi-token or multi-pool call; 30 works on every plan

const root = process.env.ATLAS_API_URL?.replace(/\/+$/, "");
if (!root) throw new Error("Set ATLAS_API_URL to the host serving the Atlas API, e.g. ATLAS_API_URL=http://127.0.0.1:8080.");
const cgKey = process.env.COINGECKO_API_KEY;
if (!cgKey) throw new Error("Set COINGECKO_API_KEY (web/.env.local is read): token names and logos come from CoinGecko.");
const cgPlan = process.env.COINGECKO_API_PLAN ?? "pro";
const CG =
  cgPlan === "demo"
    ? { root: "https://api.coingecko.com/api/v3", header: "x-cg-demo-api-key" }
    : { root: "https://pro-api.coingecko.com/api/v3", header: "x-cg-pro-api-key" };

const cgHeaders: Record<string, string> = { [CG.header]: cgKey };

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/// GET a JSON body, waiting out 429 and 503 (Retry-After, else 5 s) up to 20 times. Errors name the
/// path only, never a key. With `or404`, a 404's body is an answer too.
async function getJson(url: URL, headers: Record<string, string>, or404 = false): Promise<unknown> {
  for (let attempt = 1; ; attempt++) {
    const res = await fetch(url, { headers: { accept: "application/json", ...headers } });
    if (res.ok || (or404 && res.status === 404)) return res.json();
    if ((res.status === 429 || res.status === 503) && attempt < 20) {
      const wait = Number(res.headers.get("retry-after")) || 5;
      process.stderr.write(`  ${res.status} on ${url.pathname}, retrying in ${wait} s\n`);
      await sleep(wait * 1000);
      continue;
    }
    throw new Error(`${url.host} answered ${res.status} for ${url.pathname}${url.search}: ${(await res.text()).slice(0, 200)}`);
  }
}

const apiHeaders: Record<string, string> = process.env.ATLAS_API_KEY ? { "x-api-key": process.env.ATLAS_API_KEY } : {};
const api = (p: string, q: Record<string, string | number> = {}) => {
  const url = new URL(`${root}/public/v1${p}`);
  for (const [k, v] of Object.entries(q)) url.searchParams.set(k, String(v));
  return getJson(url, apiHeaders);
};

const dir = path.join(import.meta.dirname, "..", "snapshot");
const tmp = `${dir}.tmp`;
await rm(tmp, { recursive: true, force: true });
await mkdir(tmp);
let files = 0;
const save = async (name: string, body: unknown) => {
  await writeFile(path.join(tmp, `${name}.json`), JSON.stringify(body));
  files++;
};

type Page = { as_of: { slot: number }; next_cursor: string | null; tokens: Parameters<typeof tok>[0][] };

console.log(`Atlas API at ${root}`);
await save("meta", await api("/meta"));

// The whole ranking of each window, every page in order (the map and the lists need every token).
const ranking: Record<string, Page[]> = {};
// Tokens the apps, arbs and markets pages put first: they get a page too.
const named = new Set<string>();
/// Slot and signature of every arb the arbs pages list: each gets its own answer.
const listed = new Map<string, number>();
/// Every token those pages list: each needs its name and logo.
const shown = new Set<string>();
/// Every pool the markets page lists and the first of each token page: each needs its CoinGecko name.
const pools = new Set<string>();
for (const w of WINDOWS) {
  const pages: Page[] = [];
  let cursor: string | null = null;
  do {
    const page = (await api("/tokens", { window: w, limit: 100, ...(cursor ? { cursor } : {}) })) as Page;
    pages.push(page);
    cursor = page.next_cursor;
  } while (cursor);
  if (new Set(pages.map((p) => p.as_of.slot)).size > 1) throw new Error(`The ${w} ranking moved to newer data while it was paged; run again.`);
  ranking[w] = pages;
  await save(`tokens-${w}`, pages);
  console.log(`tokens ${w}: ${rowsOf(pages).length} tokens in ${pages.length} pages`);
  await save(`schedulers-${w}`, await api("/schedulers", { window: w }));
  const apps = (await api("/apps", { window: w })) as { apps: { top_tokens: { mint: string }[] }[] };
  const arbs = (await api("/arbs", { window: w, limit: 100 })) as { arbs: { mint: string; slot: number; signature: string }[] };
  const markets = (await api("/markets", { window: w })) as { pools: { mint: string; pool: string }[] };
  const searchers = (await api("/searchers", { window: w })) as { searchers: { top_tokens: { mint: string }[] }[] };
  for (const p of markets.pools) pools.add(p.pool);
  for (const a of arbs.arbs) listed.set(a.signature, a.slot);
  await save(`apps-${w}`, apps);
  await save(`arbs-${w}`, arbs);
  await save(`arbs-summary-${w}`, await api("/arbs/summary", { window: w }));
  await save(`markets-${w}`, markets);
  await save(`landing-${w}`, await api("/arbs/landing", { window: w }));
  await save(`searchers-${w}`, searchers);
  await save(`validators-${w}`, await api("/validators", { window: w }));
  for (const t of searchers.searchers.flatMap((x) => x.top_tokens)) shown.add(t.mint);
  for (const r of [...apps.apps.flatMap((a) => a.top_tokens), ...arbs.arbs, ...markets.pools]) shown.add(r.mint);
  for (const r of [...apps.apps.flatMap((a) => a.top_tokens.slice(0, 1)), ...arbs.arbs.slice(0, 10), ...markets.pools.slice(0, 10)]) named.add(r.mint);
}

// The arb feed the home page replays. It must end where the rankings do: one edition, one "now".
const feed = (await api("/arbs/feed", { limit: FEED_LIMIT })) as { as_of: { slot: number }; arbs: { mint: string }[] };
for (const w of WINDOWS)
  if (ranking[w][0].as_of.slot !== feed.as_of.slot) throw new Error(`The arb feed ends at slot ${feed.as_of.slot}, the ${w} ranking at ${ranking[w][0].as_of.slot}: save from an API whose data does not move.`);
await save("arbs-feed", feed);
for (const a of feed.arbs) shown.add(a.mint);
console.log(`arb feed: ${feed.arbs.length} arbs`);

// Every listed arb, swap by swap. The pools and tokens of its path need names too.
type Detail = { arb: { swaps: { pool: string | null; mint_in: string; mint_out: string }[] } };
const details: Detail[] = [];
for (const [signature, slot] of listed) details.push((await api(`/arbs/${slot}/${signature}`)) as Detail);
await save("arb-details", details);
for (const s of details.flatMap((d) => d.arb.swaps)) {
  shown.add(s.mint_in).add(s.mint_out);
  if (s.pool) pools.add(s.pool);
}
console.log(`arb details: ${details.length}`);

// A page for each token the home page or the first rows of the other pages name.
const mints = [...new Set([...pageMints(WINDOWS.map((w) => rowsOf(ranking[w]).map(tok))), ...named])].sort();
console.log(`token pages: ${mints.length}, ${mints.length * WINDOWS.length} price candle calls`);
for (const m of mints) {
  for (const w of WINDOWS) {
    const detail = (await api(`/tokens/${m}`, { window: w })) as { window: { end_time: string }; pools: { pool: string }[] };
    for (const p of detail.pools.slice(0, POOLS_NAMED)) pools.add(p.pool);
    await save(`tokens-${m}-${w}`, detail);
    await save(`tokens-${m}-series-${w}`, await api(`/tokens/${m}/series`, { window: w }));
    // CoinGecko's price candles up to the window's end, paced to leave room under its per-minute limit.
    const candles = new URL(`${CG.root}/onchain/networks/solana${ohlcvPath(m, w, lastBefore(w, detail.window.end_time))}`);
    await save(`coingecko-ohlcv-${m}-${w}`, await getJson(candles, cgHeaders, true));
    await sleep(600);
  }
  await save(`coingecko-info-${m}`, await getJson(new URL(`${CG.root}/onchain/networks/solana/tokens/${m}/info`), cgHeaders, true));
  await save(`tokens-${m}-arbs`, await api(`/tokens/${m}/arbs`, { limit: ARBS_LIMIT }));
}

// Names, symbols, logos and market data of every ranked token, and the pools' names, from CoinGecko's on-chain API.
const all = [...new Set([...WINDOWS.flatMap((w) => rowsOf(ranking[w]).map((r) => r.mint)), ...shown])].sort();
async function saveMulti(what: "tokens" | "pools", addresses: string[]) {
  const answers: unknown[] = [];
  for (let i = 0; i < addresses.length; i += CG_BATCH) {
    const url = new URL(`${CG.root}/onchain/networks/solana/${what}/multi/${addresses.slice(i, i + CG_BATCH).join(",")}`);
    answers.push(await getJson(url, cgHeaders));
  }
  await save(`coingecko-${what}`, { fetched_at: new Date().toISOString().replace(/\.\d+Z$/, "Z"), answers });
  console.log(`coingecko: ${addresses.length} ${what} in ${answers.length} calls`);
}
await saveMulti("tokens", all);
await saveMulti("pools", [...pools].sort());

// Swap the new set in: every old JSON file goes, the README stays.
for (const f of await readdir(dir)) if (f.endsWith(".json")) await rm(path.join(dir, f));
for (const f of await readdir(tmp)) await rename(path.join(tmp, f), path.join(dir, f));
await rm(tmp, { recursive: true });
console.log(`wrote ${files} files to ${dir}`);
