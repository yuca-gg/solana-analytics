import { type NextRequest, NextResponse } from "next/server";
import { isArb, isSolanaAddress } from "@/base58";

// A token page and an arb's page stream their shell before the page code runs, so a bad address caught
// there would answer 200. Checked here instead, before rendering: a path that is not a mint, or not a
// slot and a signature, gets the not-found page with a real 404 (it is rewritten to a path no route matches).
export function proxy(request: NextRequest) {
  let parts: string[] = [];
  try {
    parts = request.nextUrl.pathname.slice(1).split("/").map(decodeURIComponent);
  } catch {} // a malformed %-escape is not an address either
  const [page, a = "", b = ""] = parts;
  if (page === "arb" ? !isArb(a, b) : !isSolanaAddress(a)) return NextResponse.rewrite(new URL("/_not-found-address", request.url));
}

export const config = { matcher: ["/token/:mint", "/arb/:slot/:signature"] };
