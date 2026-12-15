import type { ReactNode } from "react";

// CoinGecko's attribution guide asks for its name or logo linked to the API page wherever its data shows.
// Plain <img> with a root-relative src: the static export rewrites "/coingecko…" for its subfolder,
// and next/image would rewrite the address before it could.
const API = "https://www.coingecko.com/en/api";

/// The credit at the top of every page: "Powered by" and the CoinGecko API lockup, its wordmark in
/// the theme's ink.
export function CoinGeckoCredit() {
  return (
    <a className="cg-credit" href={API} rel="noopener">
      Powered by
      <img className="cg-dark" src="/coingecko-api-dark.svg" width={154} height={28} alt="CoinGecko API" />
      <img className="cg-light" src="/coingecko-api-light.svg" width={154} height={28} alt="CoinGecko API" />
    </a>
  );
}

/// The source of a panel's data, beside its title: the gecko and a line naming what came from CoinGecko.
export function CoinGeckoTag({ children }: { children: ReactNode }) {
  return (
    <a className="cg-tag" href={API} rel="noopener">
      <img src="/coingecko-symbol.svg" width={28} height={28} alt="" />
      {children}
    </a>
  );
}
