import Link from "next/link";
import { bandVar } from "@/components/svg";
import { dayTime, dexName, exact, int, leak, money, pct, pct2 } from "@/format";
import type { Tok } from "@/lib/atlas";
import type { Schemas } from "@/lib/atlasApi";
import { TokenCell } from "../_shell/TokenCell";

// The home page's previews: the first rows of the views other pages show whole.

/// What a preview needs to draw a token: its cell, named and linked.
export type Cell = (mint: string) => React.ReactNode;

export const More = ({ href, children }: { href: string; children: React.ReactNode }) => (
  <Link className="more" href={href}>
    {children}
    <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M3 8h10M9 4l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  </Link>
);

/// Each app's share of the apps' long-tail volume over its share of their back-run value, on one scale.
export function AppShares({ apps }: { apps: readonly Schemas["App"][] }) {
  const max = Math.max(...apps.flatMap((a) => [a.volume_share, a.backrun_value_share]), 1);
  const bar = (v: number, color: string) => (
    <div className="share" title={pct2(v)}>
      <i style={{ width: `${(v / max) * 100}%`, background: color }} aria-hidden="true" />
      <span>{pct(v / 100)}</span>
    </div>
  );
  return (
    <>
      <ul className="keys" aria-hidden="true">
        <li>
          <i style={{ background: "var(--qty)" }} />
          Share of volume
        </li>
        <li>
          <i style={{ background: "var(--arb)" }} />
          Share of back-run value
        </li>
      </ul>
      <table className="tbl app-shares">
        <caption className="sr-only">The five apps with the most long-tail volume</caption>
        <thead className="sr-only">
          <tr>
            <th scope="col">App</th>
            <th scope="col">Share of volume, then share of back-run value</th>
          </tr>
        </thead>
        <tbody>
          {apps.map((a) => (
            <tr key={a.app}>
              <th scope="row">{a.app}</th>
              <td>
                {bar(a.volume_share, "var(--qty)")}
                {bar(a.backrun_value_share, "var(--arb)")}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

export function TopPools({ pools, cell }: { pools: readonly Schemas["MarketPool"][]; cell: Cell }) {
  const max = Math.max(...pools.map((p) => p.arb_value_usd));
  return (
    <div className="tbl-wrap">
      <table className="tbl">
        <caption className="sr-only">The five pools with the most arb value</caption>
        <thead>
          <tr>
            <th className="l" scope="col">
              Token
            </th>
            <th className="l" scope="col">
              DEX
            </th>
            <th scope="col">Arb value</th>
          </tr>
        </thead>
        <tbody>
          {pools.map((p) => (
            <tr key={p.pool}>
              <td className="l tok">{cell(p.mint)}</td>
              <td className="l wraps">{dexName(p.dex)}</td>
              <td className="val" title={`${exact(p.arb_value_usd)}, ${int(p.arb_count)} arbs`}>
                <b>{money(p.arb_value_usd)}</b>
                <div className="bar" aria-hidden="true">
                  <i style={{ width: `${(p.arb_value_usd / max) * 100}%`, background: "var(--arb)" }} />
                </div>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const route = (hops: readonly Schemas["ArbHop"][]) => hops.map((h) => dexName(h.dex)).join(" → ");

export function TopArbs({ arbs, cell }: { arbs: readonly Schemas["TopArb"][]; cell: Cell }) {
  return (
    <div className="tbl-wrap">
      <table className="tbl">
        <caption className="sr-only">The five largest arbs</caption>
        <thead>
          <tr>
            <th className="l" scope="col">
              Token
            </th>
            <th className="l" scope="col">
              Route
            </th>
            <th className="wide-only" scope="col">
              Time, UTC
            </th>
            <th scope="col">Profit</th>
          </tr>
        </thead>
        <tbody>
          {arbs.map((a) => (
            <tr key={a.signature}>
              <td className="l tok">{cell(a.mint)}</td>
              <td className="l wraps">{route(a.route)}</td>
              <td className="wide-only muted">{dayTime(a.time)}</td>
              <td title={exact(a.profit_usd)}>
                <b>{money(a.profit_usd)}</b>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/// Ten tokens ranked by leakage or by arb value. The ranking figure leads and carries the bar: in
/// the token's stratum for leakage, in the arb colour for dollars.
export function TopList({ by, list, cell }: { by: "leakage" | "arb"; list: readonly Tok[]; cell: Cell }) {
  if (list.length === 0) return <p className="none">No token with a CoinGecko coin was arbitraged in this window.</p>;
  const max = list[0].a;
  /// Leakage spans decades: its bar is on the list page's log track, $0.00001 to $100.
  const width = (t: Tok) => (by === "leakage" ? Math.min(100, ((Math.log10(t.l) + 5) / 7) * 100) : (t.a / max) * 100);
  const leakHead = "Per $1,000 traded";
  return (
    <div className="tbl-wrap">
      <table className="tbl top">
        <caption className="sr-only">Ten tokens ranked by {by === "leakage" ? "leakage" : "arb value"}</caption>
        <thead>
          <tr>
            <th className="l" scope="col">
              <span className="sr-only">Rank</span>
            </th>
            <th className="l" scope="col">
              Token
            </th>
            <th scope="col">{by === "leakage" ? leakHead : "Arb value"}</th>
            <th className="wide-only" scope="col">
              {by === "leakage" ? "Arb value" : leakHead}
            </th>
            <th className="wide-only" scope="col">
              Volume
            </th>
          </tr>
        </thead>
        <tbody>
          {list.map((t, i) => (
            <tr key={t.m}>
              <td className="l rk">{i + 1}</td>
              <td className="l tok">{cell(t.m)}</td>
              <td className="val" title={by === "arb" ? exact(t.a) : undefined}>
                <b>{by === "leakage" ? leak(t.l) : money(t.a)}</b>
                <div className="bar" aria-hidden="true">
                  <i style={{ width: `${width(t)}%`, background: by === "leakage" ? bandVar(t.b) : "var(--arb)" }} />
                </div>
              </td>
              <td className="wide-only" title={by === "leakage" ? exact(t.a) : undefined}>
                {by === "leakage" ? money(t.a) : leak(t.l)}
              </td>
              <td className="wide-only" title={exact(t.v)}>
                {money(t.v)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
