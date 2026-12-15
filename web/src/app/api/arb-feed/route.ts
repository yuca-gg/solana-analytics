import type { NextRequest } from "next/server";
import { loadArbFeed } from "@/lib/data";

/// The arb feed for the home page's panel, with the keys left on the server. It answers 200 with a
/// `Loaded`, as the pages get it: the panel says itself when a source did not answer.
export async function GET(request: NextRequest) {
  return Response.json(await loadArbFeed(request.nextUrl.searchParams.get("cursor")), { headers: { "cache-control": "no-store" } });
}
