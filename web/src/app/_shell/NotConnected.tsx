import Link from "next/link";
import type { Loaded } from "@/lib/data";

// The honest state of a view whose answer did not arrive: which source was asked and why there is
// nothing, and that no figure is shown until a real one exists. Never sample numbers in its place.
export function NotConnected({ loaded, what, list = false }: { loaded: Loaded<unknown>; what: string; list?: boolean }) {
  const { source, error } = loaded;
  let title = source === "snapshot" ? "Not in our snapshot" : "Data source not connected";
  let body =
    source === "snapshot"
      ? `This copy of the Atlas reads our saved snapshot, which does not hold ${what}. No figures are shown until real ones exist.`
      : `The live connection to the Atlas API is not set up (ATLAS_API_URL is empty), so ${what} cannot be shown. No figures are shown until real ones exist.`;
  if (error?.code === "unknown_token") {
    title = "No recorded activity";
    body = "Our data has no swap or arbitrage for this mint. A base mint such as SOL or USDC is never listed, since the Atlas measures long-tail tokens.";
  } else if (error?.code === "unknown_arb") {
    title = "Not a recorded arb";
    body = "Our data has no long-tail arb with this slot and signature.";
  } else if (error != null) {
    title = "The Atlas API did not answer";
    body =
      error.code === "rate_limited" || error.code === "unavailable"
        ? `The API is busy or briefly down, so ${what} cannot be shown. Reload ${error.retryAfter != null ? `in ${error.retryAfter} seconds` : "in a minute"}.`
        : `The request for ${what} failed (${error.code ?? `HTTP ${error.status || "unreachable"}`}). No figures are shown until a real answer arrives.`;
  }
  return (
    <div className="notice">
      <h2>{title}</h2>
      <p>{body}</p>
      <p>
        {list ? (
          <Link className="link" href="/tokens">
            Find a token in the list of all tokens
          </Link>
        ) : (
          <Link className="link" href="/methodology">
            Read how leakage is measured
          </Link>
        )}
      </p>
    </div>
  );
}
