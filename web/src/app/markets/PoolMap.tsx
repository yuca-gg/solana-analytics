import type { CSSProperties } from "react";
import { dexName, exact, int, money, pct, pct2, shortKey } from "@/format";
import type { Schemas } from "@/lib/atlasApi";
import { MapCells } from "./MapCells";
import { type Rect, arbs, squarify } from "./markets";

export const poolUrl = (pool: string) => `https://www.geckoterminal.com/solana/pools/${pool}`;

/// The map's height over its width, wide and on a phone; page.css gives the box the same ratios.
const WIDE = 0.42;
const NARROW = 1.5;

/// Where a cell sits, in percent of the map: `--x…` for the wide map and `--nx…` for the phone's.
const place = (r: Rect, n: Rect) =>
  ({
    "--x": r.x,
    "--y": r.y / WIDE,
    "--w": r.w,
    "--h": r.h / WIDE,
    "--nx": n.x,
    "--ny": n.y / NARROW,
    "--nw": n.w,
    "--nh": n.h / NARROW,
  }) as CSSProperties;

/// The pools as a treemap: area is arb value over the whole window, so the pools the API does not
/// list take the rest of the box. Both layouts are in the markup and CSS picks one by width.
export function PoolMap({ pools, count, symbols }: { pools: Schemas["MarketPool"][]; count: number; symbols: Map<string, string> }) {
  const ps = pools.filter((p) => p.arb_value_usd > 0);
  const others = count - pools.length;
  const listed = others > 0 ? Math.min(1, pools.reduce((s, p) => s + p.arb_value_share, 0) / 100) : 1;
  const values = ps.map((p) => p.arb_value_usd);
  const wide = squarify(values, 100 * listed, 100 * WIDE);
  const narrow = squarify(values, 100, 100 * NARROW * listed);
  return (
    <div className="map-box">
      <MapCells>
        {ps.map((p, i) => {
          const name = symbols.get(p.mint) ?? shortKey(p.mint);
          const dex = dexName(p.dex);
          return (
            <li
              key={p.pool}
              style={{ ...place(wide[i], narrow[i]), "--tone": `${Math.round(18 + 37 * Math.sqrt(p.arb_value_usd / values[0]))}%` } as CSSProperties}
              data-end={wide[i].x + wide[i].w / 2 > 50 || undefined}
              data-low={wide[i].y / WIDE > 50 || undefined}
              data-nlow={narrow[i].y / NARROW > 50 || undefined}
            >
              <a href={poolUrl(p.pool)} rel="noopener" aria-label={`${name}, ${dex}: ${exact(p.arb_value_usd)} arb value, ${pct2(p.arb_value_share)} of the window, ${arbs(p.arb_count)}. Open the pool on GeckoTerminal`}>
                <span className="lab" aria-hidden="true">
                  <span>
                    <b>{name}</b>
                    <span className="usd">{money(p.arb_value_usd)}</span>
                    <span className="dex">
                      <i>{dex}</i>
                    </span>
                  </span>
                </span>
              </a>
              <div className="tip" aria-hidden="true">
                <b>{exact(p.arb_value_usd)}</b>
                <span>
                  {name} on {dex}
                </span>
                <span>
                  {pct2(p.arb_value_share)} of arb value, {arbs(p.arb_count)}
                </span>
                <span className="mono">{shortKey(p.pool)}</span>
                <span className="go">Tap again to open it on GeckoTerminal</span>
              </div>
            </li>
          );
        })}
        {others > 0 && listed < 1 && (
          <li className="rest" style={place({ x: 100 * listed, y: 0, w: 100 * (1 - listed), h: 100 * WIDE }, { x: 0, y: 100 * NARROW * listed, w: 100, h: 100 * NARROW * (1 - listed) })}>
            <div>
              <b>Other pools</b> {int(others)} pools, {pct(1 - listed)} of arb value
            </div>
          </li>
        )}
      </MapCells>
    </div>
  );
}
