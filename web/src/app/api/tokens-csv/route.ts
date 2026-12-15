import type { NextRequest } from "next/server";
import { ranking } from "@/app/_shell/ranking";
import { TYPE_NAMES } from "@/lib/atlas";
import { toCsv } from "@/lib/csv";
import { parseWindow } from "@/lib/windows";

/// A window's whole ranking as CSV. The token list holds 50 rows at a time, so its download is a file
/// of its own instead of thousands of rows in every page.
export async function GET(request: NextRequest) {
  const w = parseWindow(request.nextUrl.searchParams.get("window"));
  const { data } = await ranking(w);
  if (!data) return new Response("The ranking is not available right now. Try again in a minute.", { status: 503 });
  const rows = data.toks.map((t) => {
    const id = data.ids.byMint.get(t.m);
    return [t.m, id?.name ?? null, id?.symbol ?? null, TYPE_NAMES[t.type], t.l, t.a, t.v, t.n, t.s, t.p];
  });
  const head = ["mint", "name", "symbol", "type", "leakage_per_1000_usd", "arb_value_usd", "non_wash_volume_usd", "arb_count", "unique_searchers", "pool_count"];
  // The byte order mark is how Excel knows the names are UTF-8.
  return new Response(`﻿${toCsv(head, rows)}`, { headers: { "content-type": "text/csv; charset=utf-8", "content-disposition": `attachment; filename="atlas-tokens-${w}.csv"` } });
}
