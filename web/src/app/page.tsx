import { Suspense } from "react";
import { Period } from "@/components/Controls";
import { type Kpi, KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, exact, int, leak, money, pct, span } from "@/format";
import { type ArbBucket, type MapTok, largest, merged, stats, top } from "@/lib/atlas";
import { loadApps, loadArbSummary, loadIdentities, loadMarkets, loadMeta, loadTopArbs } from "@/lib/data";
import { SPAN, WNAME, parseWindow, windowQuery } from "@/lib/windows";
import { ArbBars } from "./_home/ArbBars";
import { ArbFeed } from "./_home/ArbFeed";
import { LeakageMap } from "./_home/LeakageMap";
import { AppShares, More, TopArbs, TopList, TopPools } from "./_home/previews";
import { NotConnected } from "./_shell/NotConnected";
import { TokenCell } from "./_shell/TokenCell";
import { cgCredit, ident, ranking } from "./_shell/ranking";
import "./home.css";

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

const TITLE = "Arbitrage in Solana’s long tail";
const usd0 = (f: number) => `$${int(f)}`;

async function Home({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const [r, meta, summary, apps, markets, arbs] = await Promise.all([ranking(w), loadMeta(), loadArbSummary(w), loadApps(w), loadMarkets(w), loadTopArbs(w)]);
  const d = r.data;
  const wq = windowQuery(w);
  const topCut = meta.data?.long_tail.top_market_cap;
  const otherFloors = (meta.data?.windows ?? []).filter((f) => f.window !== w).map((f) => `${usd0(f.volume_floor_usd)} for ${f.window}`);

  const scope = (
    <Panel title="Which tokens are here" className="scope">
      <dl>
        <div>
          <dt>Long-tail token</dt>
          <dd>
            Any Solana token outside the majors: not SOL, not a stablecoin, not a wrapped or bridged asset from another chain (such as cbBTC, WBTC or WETH), not a liquid
            staking token, not backed by another crypto asset, not a tokenized stock or fund, and not in CoinGecko&rsquo;s top {topCut != null ? int(topCut) : ""} coins by
            market cap. The classification uses CoinGecko data.
          </dd>
        </div>
        <div>
          <dt>Tokens on the map</dt>
          <dd>
            Long-tail tokens with at least {d ? usd0(d.floor) : "the floor"} of non-wash volume in the {WNAME[w]} window
            {otherFloors.length > 0 && ` (${otherFloors.join(", ")})`}, so the leakage of a token with a handful of trades cannot dominate the ranking. The top tens and the
            map&rsquo;s labels name only tokens CoinGecko has a coin for.
          </dd>
        </div>
      </dl>
    </Panel>
  );

  if (!d)
    return (
      <div className="pg-home">
        <main id="main" tabIndex={-1}>
          <div className="wrap">
            <PageHead title={TITLE} window={w}>
              <Period w={w} window={null} line={SPAN[w]} live={`${WNAME[w]} window`} />
            </PageHead>
            <NotConnected loaded={r.loaded} what={`the ${WNAME[w]} ranking`} />
            <PanelGrid>{scope}</PanelGrid>
          </div>
        </main>
        <SiteFooter sources="Arbitrage and volume: our data. Names, symbols and logos: CoinGecko." />
      </div>
    );

  const { toks, window: W, floor, ids } = d;
  const k = stats(toks);
  const empty = k.tokens === 0;
  const lists = { leakage: top(toks, "leakage"), arb: top(toks, "arb") };
  const big = largest(toks, 3);
  const named = [...new Set([...lists.leakage, ...lists.arb, ...big].map((t) => t.m))];
  const pools = markets.data?.pools.slice(0, 5) ?? [];
  const biggest = arbs.data?.arbs.slice(0, 5) ?? [];

  // A pool's or an arb's token can be under the volume floor, so outside the ranking.
  const byMint = new Map(toks.map((t) => [t.m, t]));
  const extra = await loadIdentities([...pools, ...biggest].map((p) => p.mint).filter((m) => !byMint.has(m)));
  const pages = d.pages && new Set(d.pages);
  const cell = (m: string) => {
    const t = byMint.get(m);
    return <TokenCell m={m} id={ident(t ? ids : extra, m)} band={t?.b ?? -1} copy={t?.copy} href={pages && !pages.has(m) ? null : `/token/${m}${wq}`} />;
  };

  const S = summary.data;
  // The 7-day window has hundreds of buckets, thinner than a pixel on a phone.
  const buckets = merged((S?.series ?? []).map((p): ArbBucket => [Date.parse(p.bucket_start_time), p.arb_value_usd, p.backrun_value_usd]), 96);
  const bucketSpan = buckets.length > 1 ? span((buckets[buckets.length - 1][0] - buckets[0][0]) / (buckets.length - 1) / 1000) : null;

  const kpis: Kpi[] = [];
  if (S) {
    const T = S.totals;
    kpis.push(
      { label: "Arb value", value: <span title={exact(T.arb_value_usd)}>{money(T.arb_value_usd)}</span>, note: `${int(T.arb_count)} arbs` },
      { label: "From back-runs", value: T.arb_value_usd > 0 ? pct(T.backrun_value_usd / T.arb_value_usd) : "None", note: `${money(T.backrun_value_usd)} in ${int(T.backrun_count)} arbs` },
    );
  }
  kpis.push(
    { label: "Leakage, all tokens", value: leak(k.overallLeak), note: `per $1,000 of ${money(k.volume)} traded` },
    { label: "Leakage, median token", value: k.medianArbitraged == null ? "None" : leak(k.medianArbitraged), note: "per $1,000, arbitraged tokens only" },
    { label: "Tokens arbitraged", value: int(k.arbitraged), note: `of ${int(k.tokens)} above the ${usd0(floor)} floor` },
  );
  if (S) kpis.push({ label: "Searchers", value: int(S.totals.unique_searchers), note: "distinct fee payers" });

  const sources =
    `Arbitrage and volume: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)})${W.partial ? `, partial: ${span(W.covered_seconds)} of ${SPAN[w]} covered` : ""}. ` +
    `Volume excludes wash trades; leakage is arb value divided by non-wash volume, times 1,000. Names, symbols and logos: ${cgCredit(ids)}; a token it has no name for shows its mint.`;

  return (
    <div className="pg-home">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title={TITLE} window={w}>
            <Period w={w} window={W} line={`${SPAN[w]} to ${dayTime(W.end_time)} UTC`} live={`${WNAME[w]} window: ${int(k.tokens)} tokens`} />
          </PageHead>
          <KpiStrip items={kpis} />

          <PanelGrid>
            <Panel
              title="Leakage and volume of every token"
              hint="One dot per token. Across: non-wash volume. Up: dollars arbitrageurs took per $1,000 of it. Both axes are logarithmic."
              span={8}
              className="map"
              action={<More href={`/tokens${wq}`}>All {int(k.tokens)} tokens</More>}
            >
              {empty ? (
                <p className="none">No long-tail token reached {usd0(floor)} of non-wash volume in this window. A longer window may have some.</p>
              ) : (
                <>
                  <LeakageMap
                    pts={toks.map((t): MapTok => {
                      const i = ids.byMint.get(t.m);
                      const p: MapTok = [t.m, Math.round(t.v), t.a, t.n, t.s];
                      if (t.copy) p.push(t.copy[0], i?.symbol ?? "", t.copy[1]);
                      else if (i) p.push(i.name, i.symbol);
                      return p;
                    })}
                    logos={Object.fromEntries(named.map((m) => [m, ids.byMint.get(m)?.image ?? null]))}
                    floor={floor}
                    bands={k.bands}
                    zero={k.zero}
                    leaky={lists.leakage.slice(0, 3).map((t) => t.m)}
                    taken={lists.arb.slice(0, 4).map((t) => t.m)}
                    largest={big.map((t) => t.m)}
                    pages={d.pages}
                    wq={wq}
                  />
                  <div className="panel-foot">
                    <p>Hover or tap a dot for its figures; select it to open its token page. <span className="kb">Labeled tokens are reachable with Tab. </span>A ring marks the token of each arb as it lands in the feed.</p>
                    <p>
                      {int(k.arbitraged)} arbitraged, {int(k.zero)} with no arb
                    </p>
                  </div>
                </>
              )}
            </Panel>
            <ArbFeed wq={wq} />

            <Panel
              title="Arb value over time"
              hint={`Profit of every long-tail arb${bucketSpan ? `, one bar per ${bucketSpan}` : ""}. A back-run follows an identified trade in the same batch of block data.`}
              span={7}
              action={<More href={`/arbs${wq}`}>Arbs in detail</More>}
            >
              {buckets.length ? <ArbBars key={w} buckets={buckets} end={Date.parse(S!.window.end_time)} /> : <NotConnected loaded={summary} what="the arb summary" />}
            </Panel>
            <Panel title="Apps: volume and back-runs" hint="The five apps with the most long-tail volume, as shares of all listed apps." span={5} action={<More href={`/apps${wq}`}>All apps</More>}>
              {apps.data ? (
                <>
                  <AppShares apps={apps.data.apps.slice(0, 5)} />
                  <div className="panel-foot">
                    <p>{pct(apps.data.attributed_backrun_share / 100)} of back-run value followed a trade from a listed app.</p>
                  </div>
                </>
              ) : (
                <NotConnected loaded={apps} what="the app breakdown" />
              )}
            </Panel>

            <Panel title="Largest arbs" hint="Profit before fees and tips, and the DEXes the arb went through." span={7} action={<More href={`/arbs${wq}`}>Largest 100</More>}>
              {arbs.data ? <TopArbs arbs={biggest} cell={cell} /> : <NotConnected loaded={arbs} what="the largest arbs" />}
            </Panel>
            <Panel title="Pools with the most arb value" hint="Each arb&rsquo;s profit, split evenly over the pools it used." span={5} action={<More href={`/markets${wq}`}>All pools</More>}>
              {markets.data ? <TopPools pools={pools} cell={cell} /> : <NotConnected loaded={markets} what="the pool breakdown" />}
            </Panel>

            <Panel title="Highest leakage" hint="Dollars taken per $1,000 traded, tokens with a CoinGecko coin. Bars are on a log scale." span={6} action={<More href={`/tokens${wq}`}>By leakage</More>}>
              <TopList by="leakage" list={lists.leakage} cell={cell} />
            </Panel>
            <Panel
              title="Most arb value"
              hint="Dollars taken in the window, tokens with a CoinGecko coin."
              span={6}
              action={<More href={`/tokens?${new URLSearchParams({ ...(wq && { window: w }), sort: "arb_value_usd" })}`}>By arb value</More>}
            >
              <TopList by="arb" list={lists.arb} cell={cell} />
            </Panel>

            {scope}
          </PanelGrid>
        </div>
      </main>
      <SiteFooter sources={empty ? "" : sources} />
    </div>
  );
}

export default function Page({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Home searchParams={searchParams} />
    </Suspense>
  );
}
