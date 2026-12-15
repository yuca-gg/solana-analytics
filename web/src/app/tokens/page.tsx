import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { CoinGeckoTag } from "@/components/CoinGecko";
import { Period } from "@/components/Controls";
import { CsvButton } from "@/components/CsvButton";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { bandVar } from "@/components/svg";
import { dayTime, exact, int, leak, money, pct, span } from "@/format";
import { TYPE_NAMES, type Tok, type TokenType, byType } from "@/lib/atlas";
import { SPAN, WNAME, parseWindow, windowQuery } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { TokenCell } from "../_shell/TokenCell";
import { cgCredit, ident, ranking } from "../_shell/ranking";
import { ClearFilter, Filter, LinkedRow, ListPager, SortHeader, SortSelect, TypeSelect } from "./ListControls";
import { SORTS, type SortKey } from "./sorts";
import "./page.css";

export const metadata: Metadata = { title: "All tokens" };

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

const PER = 50;
const BANDS = ["No arb recorded", "Under $0.01", "$0.01 to $0.10", "$0.10 to $1", "$1 to $10", "$10 and up"];
/// The URL's short sort names, as the home page writes them.
const ALIAS: Record<string, SortKey> = { leakage: "leakage_rate", arb_value: "arb_value_usd", volume: "volume_usd" };
const KEY: Record<SortKey, (t: Tok) => number> = {
  leakage_rate: (t) => t.l,
  arb_value_usd: (t) => t.a,
  volume_usd: (t) => t.v,
  arb_count: (t) => t.n,
  unique_searchers: (t) => t.s,
  pool_count: (t) => t.p,
};
const one = (v: string | string[] | undefined) => (typeof v === "string" ? v : "");

async function Tokens({ searchParams }: { searchParams: SearchParams }) {
  const sp = await searchParams;
  const w = parseWindow(sp.window);
  const wantSort = ALIAS[one(sp.sort)] ?? one(sp.sort);
  const sort: SortKey = SORTS.some(([k]) => k === wantSort) ? (wantSort as SortKey) : "leakage_rate";
  const q = one(sp.q).trim();
  const type = Object.hasOwn(TYPE_NAMES, one(sp.type)) ? (one(sp.type) as TokenType) : null;
  const r = await ranking(w);
  const d = r.data;
  const title = (W: Parameters<typeof Period>[0]["window"], live: string) => (
    <PageHead title="All tokens" window={w}>
      <Period w={w} window={W} line={W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC` : SPAN[w]} live={live} />
    </PageHead>
  );

  if (!d)
    return (
      <div className="pg-tokens">
        <main id="main" tabIndex={-1}>
          <div className="wrap">
            {title(null, `${WNAME[w]} window`)}
            <NotConnected loaded={r.loaded} what={`the ${WNAME[w]} ranking`} />
          </div>
        </main>
        <SiteFooter sources="Arbitrage and volume: our data. Names, symbols and logos: CoinGecko." />
      </div>
    );

  const { toks, window: W, floor, ids, pages } = d;
  const pageSet = pages && new Set(pages);
  const wq = windowQuery(w);
  const key = KEY[sort];
  // Always descending as the API ranks; ties fall back to volume.
  const ranked = [...toks].sort((x, y) => key(y) - key(x) || y.v - x.v);
  const rank = new Map(ranked.map((t, i) => [t.m, i + 1]));
  const needle = q.toLowerCase();
  const list = ranked.filter((t) => {
    if (type && t.type !== type) return false;
    const i = ids.byMint.get(t.m);
    return !needle || `${i?.name ?? ""} ${i?.symbol ?? ""} ${t.m}`.toLowerCase().includes(needle);
  });
  // What the list is filtered by, in words; empty when it is whole.
  const what = [q && `“${q}”`, type && `type ${TYPE_NAMES[type]}`].filter(Boolean).join(" and ");
  // A type's link keeps the rest of the view: the window, the sort and the text filter.
  const typeHref = (t: TokenType) => {
    const p = new URLSearchParams(windowQuery(w));
    if (one(sp.sort)) p.set("sort", one(sp.sort));
    if (q) p.set("q", q);
    p.set("type", t);
    return `/tokens?${p}#ranking`;
  };
  const nPages = Math.max(1, Math.ceil(list.length / PER));
  const page = Math.min(nPages, Math.max(1, Number.parseInt(one(sp.page), 10) || 1));
  const from = (page - 1) * PER;
  const slice = list.slice(from, from + PER);
  const sortLabel = SORTS.find(([k]) => k === sort)![1].toLowerCase();
  const range = list.length ? `${int(from + 1)}\u2060–\u2060${int(from + slice.length)}` : "0";
  const cols: [string, SortKey, string][] = [
    ["c-fig", "arb_value_usd", "Arb value"],
    ["c-fig", "volume_usd", "Non-wash volume"],
    ["c-fig", "arb_count", "Arbs"],
    ["c-fig", "unique_searchers", "Searchers"],
    ["c-pools", "pool_count", "Pools"],
  ];

  return (
    <div className="pg-tokens">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          {title(W, `${WNAME[w]} window: ${int(toks.length)} tokens`)}

          <PanelGrid>
            {toks.length > 0 && (
              <Panel
                title="Leakage by token type"
                action={<CoinGeckoTag>Types: CoinGecko categories</CoinGeckoTag>}
                hint={
                  <>
                    By CoinGecko category, then launchpad. Most memes have no category there and count as launchpad tokens (Pump.fun and others). Stablecoins, wrapped
                    or staked tokens and tokenized stocks are not long tail.{" "}
                    <Link className="link" href="/methodology#long-tail">
                      How types are assigned
                    </Link>
                  </>
                }
              >
                <table className="tbl types">
                  <caption className="sr-only">Tokens, volume, arb value and leakage by token type, {SPAN[w]}, highest arb value first</caption>
                  <thead>
                    <tr>
                      <th scope="col" className="l">
                        Type
                      </th>
                      <th scope="col">Tokens</th>
                      <th scope="col">Non-wash volume</th>
                      <th scope="col">Arb value</th>
                      <th scope="col" className="l">
                        Share of arb value
                      </th>
                      <th scope="col">Leakage per $1,000</th>
                    </tr>
                  </thead>
                  <tbody>
                    {byType(toks).map((r) => (
                      <tr key={r.type}>
                        <th scope="row">
                          <Link className="link" href={typeHref(r.type)} replace aria-current={r.type === type || undefined}>
                            {TYPE_NAMES[r.type]}
                          </Link>
                        </th>
                        <td data-label="Tokens">{int(r.tokens)}</td>
                        <td data-label="Volume" title={exact(r.volume)}>
                          {money(r.volume)}
                        </td>
                        <td className="c-arb" data-label="Arb" title={exact(r.arb)}>
                          {money(r.arb)}
                        </td>
                        <td className="c-share">
                          <div>
                            <div className="bar" aria-hidden="true">
                              {r.arb > 0 && <i style={{ width: `${r.share * 100}%` }} />}
                            </div>
                            <span>{pct(r.share)}</span>
                          </div>
                        </td>
                        <td data-label="Per $1,000" title={r.arb > 0 ? `$${r.leak.toPrecision(4)} per $1,000` : "No arb recorded"}>
                          {leak(r.leak)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </Panel>
            )}
            <Panel
              title={`${int(toks.length)} tokens, ranked by ${sortLabel}`}
              hint={
                <>
                  Long-tail tokens with at least ${int(floor)} of non-wash volume in the window. Leakage is the dollars arbitrageurs took per $1,000 of that volume.{" "}
                  <Link className="link" href="/methodology">
                    How leakage is measured
                  </Link>
                </>
              }
            >
              <div className="toolbar" id="ranking">
                <Filter q={q} />
                <TypeSelect type={type} />
                <SortSelect sort={sort} />
                <CsvButton file={`atlas-tokens-${w}.csv`} what="all tokens" href={`/api/tokens-csv${wq}`} />
                <p className="showing" role="status">
                  {what ? (list.length ? `${int(list.length)} of ${int(toks.length)} tokens match ${what}, showing ${range}` : `No tokens match ${what}`) : `Showing ${range} of ${int(toks.length)}, ranked by ${sortLabel}`}
                </p>
              </div>
              <div className="tbl-wrap">
                <table className="rows" id="rows">
                  <caption className="sr-only">
                    {what ? `Tokens that match ${what}` : "All tokens"}, ranked by {sortLabel}, {SPAN[w]}, page {page} of {nPages}
                  </caption>
                  <thead>
                    <tr>
                      <th scope="col" className="rk l">
                        <span className="sr-only">Rank</span>
                      </th>
                      <th scope="col" className="tok l">
                        Token
                      </th>
                      <SortHeader k="leakage_rate" label="Leakage per $1,000" current={sort} className="lk l" />
                      {cols.map(([cls, k, label]) => (
                        <SortHeader key={k} k={k} label={label} current={sort} className={cls} />
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {slice.map((t) => {
                      const href = pageSet && !pageSet.has(t.m) ? null : `/token/${t.m}${wq}`;
                      return (
                        <LinkedRow key={t.m} href={href}>
                          <td className="rk">{int(rank.get(t.m)!)}</td>
                          <td className="tok">
                          <TokenCell m={t.m} id={ident(ids, t.m)} band={t.b} href={href} copy={t.copy} unlisted type={TYPE_NAMES[t.type]} />
                          </td>
                          <td className="lk">
                            <div className="lk-cell">
                              <b className={t.a > 0 ? undefined : "none"} title={t.a > 0 ? `$${t.l.toPrecision(4)} per $1,000` : "No arb recorded"}>
                                {leak(t.l)}
                              </b>
                              <div className="bar log" aria-hidden="true">
                                {t.a > 0 && <i style={{ width: `${Math.max(1.5, Math.min(100, ((Math.log10(t.l) + 5) / 7) * 100))}%`, background: bandVar(t.b) }} />}
                              </div>
                            </div>
                          </td>
                          {/* Phone: the figures share one wrapped line under the bar. */}
                          <td className="figs">
                            <span data-label="Arb">{money(t.a)}</span>
                            <span data-label="Volume">{money(t.v)}</span>
                            <span data-label="Arbs">{int(t.n)}</span>
                            <span data-label="Searchers">{int(t.s)}</span>
                            <span data-label="Pools">{int(t.p)}</span>
                          </td>
                          <td className="c-fig" title={exact(t.a)}>
                            {money(t.a)}
                          </td>
                          <td className="c-fig" title={exact(t.v)}>
                            {money(t.v)}
                          </td>
                          <td className="c-fig">{int(t.n)}</td>
                          <td className="c-fig">{int(t.s)}</td>
                          <td className="c-pools">{int(t.p)}</td>
                        </LinkedRow>
                      );
                    })}
                    {slice.length === 0 && (
                      <tr className="empty">
                        <td colSpan={9}>
                          {toks.length === 0 ? (
                            <p>No long-tail token reached ${int(floor)} of non-wash volume in this window. A longer window may have some.</p>
                          ) : (
                            <>
                              <p>
                                No token above the floor matches {what}. A token below ${int(floor)} of non-wash volume is not listed.
                              </p>
                              <ClearFilter />
                            </>
                          )}
                        </td>
                      </tr>
                    )}
                  </tbody>
                </table>
              </div>
              <div className="below">
                <ListPager page={page} pages={nPages} />
                <ul className="key" aria-label="Leakage classes, USD per $1,000 traded">
                  {[5, 4, 3, 2, 1, 0].map((k) => (
                    <li key={k}>
                      <i aria-hidden="true" style={{ background: `var(--s${k})` }} />
                      {BANDS[k]}
                    </li>
                  ))}
                </ul>
              </div>
              <p className="notes">
                Bars place leakage on a log scale from $0.00001 to $100 per $1,000 traded, broken at each class edge; tokens with no arb recorded have no bar. Arb value is
                the profit of every arb attributed to the token. Volume excludes same-pool wash trades.
              </p>
            </Panel>
          </PanelGrid>
        </div>
      </main>
      <SiteFooter
        sources={
          `Arbitrage and volume: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)})${W.partial ? `, partial: ${span(W.covered_seconds)} of ${SPAN[w]} covered` : ""}. ` +
          `Names, symbols and logos: ${cgCredit(ids)}; a token it has no name for shows its mint. Token types: CoinGecko categories and launchpad data.`
        }
      />
    </div>
  );
}

export default function Page({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Tokens searchParams={searchParams} />
    </Suspense>
  );
}
