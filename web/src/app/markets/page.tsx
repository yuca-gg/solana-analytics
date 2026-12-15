import type { Metadata } from "next";
import { Suspense } from "react";
import { CoinGeckoTag } from "@/components/CoinGecko";
import { CsvButton } from "@/components/CsvButton";
import { KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, dexName, exact, int, money, pct, pct2, shortKey, span } from "@/format";
import { loadIdentities, loadMarkets, loadPools, tokenPages } from "@/lib/data";
import { SECS, SPAN, WNAME, parseWindow, windowQuery } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { TokenCell } from "../_shell/TokenCell";
import { cgCredit, ident } from "../_shell/ranking";
import { DexRank, PairMatrix } from "./DexPairs";
import { PoolMap, poolUrl } from "./PoolMap";
import { ShowAll } from "./ShowAll";
import "./page.css";

export const metadata: Metadata = { title: "Pools & DEXes" };

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

async function Markets({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const [loaded, pages] = await Promise.all([loadMarkets(w), tokenPages()]);
  const d = loaded.data;
  const W = d?.window;
  const [ids, named] = await Promise.all([loadIdentities(d?.pools.map((p) => p.mint) ?? []), loadPools(d?.pools.map((p) => p.pool) ?? [])]);
  const wq = windowQuery(w);

  const views = () => {
    if (!d) return <NotConnected loaded={loaded} what="the pools and DEXes" />;
    if (!d.pools.length) return <p className="none">No long-tail arb was recorded in this window. A longer window may have some.</p>;
    const top10 = d.pools.slice(0, 10);
    const share = (ps: typeof top10) => ps.reduce((s, p) => s + p.arb_value_share, 0);
    // The window's arb value, from the listed pools' dollars and their shares of it.
    const all = (d.pools.reduce((s, p) => s + p.arb_value_usd, 0) / share(d.pools)) * 100;
    const dexes = new Set([...d.pools.map((p) => p.dex), ...d.dex_pairs.flatMap((p) => [p.buy_dex, p.sell_dex])].filter(Boolean));
    const two = d.two_leg_value_usd;
    const symbols = new Map(d.pools.flatMap((p) => (ids.byMint.get(p.mint)?.symbol ? [[p.mint, ids.byMint.get(p.mint)!.symbol] as const] : [])));
    return (
      <>
        <KpiStrip
          items={[
            { label: "Pools used by arbs", value: int(d.pool_count), note: "long-tail arbs, any number of legs" },
            { label: "In the ten largest pools", value: pct(share(top10) / 100), note: `${money(top10.reduce((s, p) => s + p.arb_value_usd, 0))} of arb value` },
            { label: "Two-leg arb value", value: <span title={exact(two)}>{money(two)}</span>, note: all > 0 ? `${pct(Math.min(1, two / all))} of arb value; buy and sell both decoded` : undefined },
            { label: "DEXes seen", value: int(dexes.size), note: `in two-leg arbs and the ${d.pools.length} pools listed` },
          ]}
        />
        <PanelGrid>
          <Panel title="Arb value by pool" hint="Area is a pool’s share of the window’s arb value, each arb’s profit split evenly over the pools it used. Stronger color is more value.">
            <a className="to-table" href="#pools">
              Skip to the pool table
            </a>
            <PoolMap pools={d.pools} count={d.pool_count} symbols={symbols} />
            <div className="panel-foot">
              <p>Each pool opens on GeckoTerminal.</p>
            </div>
          </Panel>
          {d.dex_pairs.length > 0 && two > 0 && (
            <>
              <Panel
                title="Where two-leg arbs buy and sell"
                span={8}
                hint="Arb value by the DEX the token was bought on and the DEX it was sold on. Only two-leg arbs with both the buy and the sell decoded count."
                action={
                  <CsvButton
                    file={`atlas-dex-pairs-${w}.csv`}
                    what="DEX pairs"
                    head={["buy_dex", "sell_dex", "arb_count", "arb_value_usd"]}
                    rows={d.dex_pairs.map((p) => [dexName(p.buy_dex), dexName(p.sell_dex), p.arb_count, p.arb_value_usd])}
                  />
                }
              >
                <PairMatrix pairs={d.dex_pairs} total={two} />
              </Panel>
              <Panel title="Two-leg arb value by DEX" span={4} hint="Each arb’s value split evenly between the DEX bought on and the DEX sold on.">
                <DexRank pairs={d.dex_pairs} total={two} />
              </Panel>
            </>
          )}
          <Panel
            title="Pools with the most arb value"
            className="pools"
            action={
              <div className="panel-acts">
                <CoinGeckoTag>Names and liquidity: CoinGecko</CoinGeckoTag>
                <CsvButton
                  file={`atlas-pools-${w}.csv`}
                  what="pools"
                  head={["pool", "pool_name", "dex", "mint", "token_name", "token_symbol", "liquidity_usd", "arb_count", "arb_value_usd", "arb_value_share_percent"]}
                  rows={d.pools.map((p) => {
                    const [id, info] = [ids.byMint.get(p.mint), named.get(p.pool)];
                    return [p.pool, info?.name ?? null, dexName(p.dex), p.mint, id?.name ?? null, id?.symbol ?? null, info?.reserve ?? null, p.arb_count, p.arb_value_usd, p.arb_value_share];
                  })}
                />
              </div>
            }
            hint={d.pools.length < d.pool_count ? `The ${d.pools.length} largest of ${int(d.pool_count)}. The token is the one most of the pool’s arb value came from. Liquidity is what the pool held when CoinGecko was last asked.` : "The token is the one most of the pool’s arb value came from. Liquidity is what the pool held when CoinGecko was last asked."}
          >
            <ShowAll
              id="pools"
              what="listed pools"
              shown={20}
              head={
                <thead>
                  <tr>
                    <th scope="col" className="l">
                      Pool
                    </th>
                    <th scope="col" className="l">
                      DEX
                    </th>
                    <th scope="col" className="l">
                      Token
                    </th>
                    <th scope="col">Liquidity</th>
                    <th scope="col">Arbs</th>
                    <th scope="col">Arb value</th>
                    <th scope="col">Share of arb value</th>
                  </tr>
                </thead>
              }
              rows={d.pools.map((p) => ({ ...p, info: named.get(p.pool) })).map((p) => (
                <tr key={p.pool}>
                  <td className="l pool">
                    <a className="link" href={poolUrl(p.pool)} rel="noopener" title={p.pool} aria-label={`Pool ${p.info?.name ?? ""} ${shortKey(p.pool)} on GeckoTerminal`}>
                      {p.info?.name} <span className="mono">{shortKey(p.pool)}</span>
                    </a>
                  </td>
                  <td className="l dex">{dexName(p.dex)}</td>
                  <td className="l token">
                    <TokenCell m={p.mint} id={ident(ids, p.mint)} band={-1} href={pages && !pages.includes(p.mint) ? null : `/token/${p.mint}${wq}`} />
                  </td>
                  <td className="liq" title={p.info?.reserve ? exact(p.info.reserve) : undefined}>
                    {p.info?.reserve ? money(p.info.reserve) : "Not known"}
                  </td>
                  <td className="arbs" data-label={p.arb_count === 1 ? "arb" : "arbs"}>
                    {int(p.arb_count)}
                  </td>
                  <td className="value">{exact(p.arb_value_usd)}</td>
                  <td className="share">{pct2(p.arb_value_share)}</td>
                </tr>
              ))}
            />
          </Panel>
        </PanelGrid>
      </>
    );
  };

  return (
    <div className="pg-markets">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Pools & DEXes" window={w}>
            <p>{W ? `The pools and DEXes long-tail arbs go through, ${SPAN[w]} to ${dayTime(W.end_time)} UTC.` : `The pools and DEXes long-tail arbs go through, ${SPAN[w]}.`}</p>
            {W?.partial && (
              <p className="partial">
                Partial window. Our data starts on {dayTime(W.start_time)} UTC, so this window covers{" "}
                <b>
                  {span(W.covered_seconds)} of the {SPAN[w]}
                </b>{" "}
                ({Math.round((W.covered_seconds / SECS[w]) * 100)}%).
              </p>
            )}
            <p className="sr-only" role="status">
              {d ? `${WNAME[w]} window: ${int(d.pool_count)} pools` : `${WNAME[w]} window`}
            </p>
          </PageHead>
          {views()}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Arb value, pools and DEXes: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}). Names, symbols, logos and pool liquidity: ${cgCredit(ids)}.`
            : "Arb value, pools and DEXes: our data. Names, symbols, logos and pool liquidity: CoinGecko."
        }
      />
    </div>
  );
}

export default function MarketsPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Markets searchParams={searchParams} />
    </Suspense>
  );
}
