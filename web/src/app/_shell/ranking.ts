import "server-only";
import { type Ident, type Tok, rowsOf, tok } from "@/lib/atlas";
import { type Identities, loadIdentities, loadRanking, tokenPages } from "@/lib/data";
import { date } from "@/format";
import type { TimeWindow } from "@/lib/windows";

/// A window's whole ranking as the pages use it: every token with its recomputed leakage, the
/// resolved window, the floor, CoinGecko's identities and which mints have a page.
export async function ranking(w: TimeWindow) {
  const [loaded, pages] = await Promise.all([loadRanking(w), tokenPages()]);
  const first = loaded.data?.[0];
  if (!loaded.data || !first) return { loaded, data: null };
  const toks = rowsOf(loaded.data).map(tok);
  const ids = await loadIdentities(toks.map((t) => t.m));
  return { loaded, data: { toks, window: first.window, floor: first.volume_floor_usd, asOf: first.as_of, ids, pages } };
}

/// A token's identity for the client: name, symbol and, when `logo`, its logo URL.
export function ident(ids: Identities, m: string, logo = true): Ident | null {
  const i = ids.byMint.get(m);
  return i ? [i.name, i.symbol, logo ? i.image : null] : null;
}

/// "CoinGecko, 11 Dec 2026", or what the page says when CoinGecko was not asked.
export const cgCredit = (ids: Identities) => (ids.fetchedAt ? `CoinGecko, ${date(ids.fetchedAt)}` : "CoinGecko, not connected");
