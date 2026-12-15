"use client";

import { useState } from "react";

/// A token's CoinGecko logo, round. Without one, or when it fails to load, a monogram: the first
/// letter of the symbol (or mint) ringed in the token's stratum colour.
export function Logo({ image, symbol, mint, band, size = 32 }: { image: string | null; symbol: string | null; mint: string; band: number; size?: number }) {
  const [failed, setFailed] = useState(false);
  if (image && !failed)
    // A remote CoinGecko image, shown as served: next/image would need every logo host configured.
    return <img className="logo" src={image} width={size} height={size} alt="" decoding="async" loading="lazy" referrerPolicy="no-referrer" onError={() => setFailed(true)} />;
  return (
    <span className="logo mono-mark" aria-hidden="true" style={{ width: size, height: size, borderColor: `var(--s${band + 1})` }}>
      {(symbol || mint).slice(0, 1).toUpperCase()}
    </span>
  );
}
