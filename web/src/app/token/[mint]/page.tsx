import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { type CSSProperties, type ReactNode, Suspense } from "react";
import { isSolanaAddress } from "@/base58";
import { CopyButton } from "@/components/CopyButton";
import { type Kpi, KpiStrip } from "@/components/KpiStrip";
import { Logo } from "@/components/Logo";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { BAND_NAMES, bandVar } from "@/components/svg";
import { date, dayTime, dayTimeSec, dexName, exact, int, leak, money, pct, sameNameText, shortKey, span, units } from "@/format";
import { PROFIT_MINTS, TYPE_NAMES, bandOf, standing } from "@/lib/atlas";
import { CANDLES, moved } from "@/lib/candles";
import { loadCandles, loadIdentities, loadPools, loadToken, loadTokenArbs, loadTokenInfo, loadTokenSeries } from "@/lib/data";
import { SPAN, WNAME, parseWindow } from "@/lib/windows";
import { NotConnected } from "../../_shell/NotConnected";
import { cgCredit, ranking } from "../../_shell/ranking";
import { LongTable } from "./LongTable";
import { Ruler } from "./Ruler";
import { SeriesChart } from "./SeriesChart";
import { type Bucket, points, px } from "./series";
import "./page.css";

export const metadata: Metadata = { title: "Token" };

type Params = Promise<{ mint: string }>;
type SearchParams = Promise<Record<string, string | string[] | undefined>>;

/// One bar per part on a 0-100% scale, in the neutral quantity mark unless the part is arb value.
function Split({ title, parts }: { title?: string; parts: { label: string; share: number; value?: string; arb?: boolean }[] }) {
  return (
    <div className="split">
      {title && <h3>{title}</h3>}
      <ul>
        {parts.map((p) => (
          <li key={p.label}>
            <span>{p.label}</span>
            <div className="bar" aria-hidden="true">
              <i className={p.arb ? "arb" : undefined} style={{ width: `${p.share * 100}%` }} />
            </div>
            <span className="v">{p.value}</span>
            <span className="p">{pct(p.share)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/// The figures of a chart as a table, behind a disclosure.
function Figures({ label, head, rows }: { label: string; head: string[]; rows: string[][] }) {
  return (
    <details className="data">
      <summary>
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M4 2l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        {label}
      </summary>
      <div className="scroll" role="region" aria-label={label} tabIndex={0}>
        <table className="tbl">
          <thead>
            <tr>
              {head.map((h, i) => (
                <th key={h} className={i ? undefined : "l"} scope="col">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r[0]}>
                {r.map((c, i) => (
                  <td key={head[i]} className={i ? undefined : "l"}>
                    {c}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}

async function TokenBody({ params, searchParams }: { params: Params; searchParams: SearchParams }) {
  const { mint } = await params;
  if (!isSolanaAddress(mint)) notFound();
  const w = parseWindow((await searchParams).window);
  const [detail, series, arbs, r, info] = await Promise.all([loadToken(mint, w), loadTokenSeries(mint, w), loadTokenArbs(mint), ranking(w), loadTokenInfo(mint)]);
  // The ranking names only the tokens above the window's floor; this one may be under it.
  const ids = r.data?.ids.byMint.has(mint) ? r.data.ids : await loadIdentities([mint]);
  const cg = ids.byMint.get(mint) ?? null;
  const name = cg?.name || detail.data?.classification.copy_of?.name || shortKey(mint);
  const det = detail.data;
  const W = det?.window ?? null;
  const T = det?.token ?? null;
  const L = T && T.volume_usd > 0 ? (T.arb_value_usd / T.volume_usd) * 1000 : 0;
  const band = T && T.arb_value_usd > 0 ? bandOf(L) : -1;
  const copy = det?.classification.copy_of ?? null;
  const type = det?.classification.token_type;

  const page = (body: ReactNode, sources: string) => (
    <div className="pg-token">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title={name} window={w}>
            <Logo image={cg?.image ?? null} symbol={cg?.symbol ?? null} mint={mint} band={band} size={56} />
            <div className="who">
              {cg?.symbol && cg.symbol.toLowerCase() !== name.toLowerCase() && <b>{cg.symbol}</b>}
              {type && <span>Type: {TYPE_NAMES[type]}</span>}
              {info.graduatedAt && <span>Left its launchpad on {date(info.graduatedAt)}</span>}
              {copy && (
                <span className="tok-copy">
                  <svg width="11" height="11" viewBox="0 0 12 12" aria-hidden="true">
                    <path d="M6 1a5 5 0 1 0 0 10A5 5 0 0 0 6 1zM6 5.5v3M6 3.3v.1" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
                  </svg>
                  {sameNameText(copy.holders)}
                </span>
              )}
              <span className="addr">
                <span className="mono">{mint}</span>
                <CopyButton text={mint} what="mint address" />
              </span>
              <a className="link" href={`https://www.geckoterminal.com/solana/tokens/${mint}`} rel="noopener">
                Open on GeckoTerminal
              </a>
            </div>
            <p>{W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC` : SPAN[w]}</p>
            {W?.partial && (
              <p className="partial">
                Partial window. Our data starts on {dayTime(W.start_time)} UTC, so this window covers{" "}
                <b>
                  {span(W.covered_seconds)} of the {SPAN[w]}
                </b>
                .
              </p>
            )}
            <p className="sr-only" role="status">
              {`${WNAME[w]} window`}
            </p>
          </PageHead>
          {body}
        </div>
      </main>
      <SiteFooter sources={sources} />
    </div>
  );

  if (!det || !W || !T) return page(<NotConnected loaded={detail} what="this token’s figures" list />, "Arbitrage, volume and pools: our data. Name, logo and market data: CoinGecko.");

  const quiet = T.volume_usd === 0 && T.wash_volume_usd === 0 && T.arb_count === 0;
  const ranked = !quiet && det.passes_volume_floor;
  const ctx = r.data ? standing(r.data.toks, mint) : null;
  const traded = T.volume_usd + T.wash_volume_usd;
  const buckets = (series.data?.points ?? []).map((p): Bucket => [p.bucket_start_time, p.arb_value_usd, p.volume_usd, p.wash_volume_usd, p.arb_count]);
  const P = points(buckets, W.end_time);
  const nb = P.length;
  const each = nb > 1 ? `, about ${int((Date.parse(P[nb - 1].t) - Date.parse(P[0].t)) / (nb - 1) / 60e3)} minutes each` : "";
  const cs = quiet ? null : await loadCandles(mint, w, W);
  const candle = CANDLES[w];
  const slots = Math.floor(W.covered_seconds / candle.secs);
  const move = moved(w, cs ?? [], P);

  const market: Kpi[] = cg
    ? [
        ...(cg.price ? [{ label: "Price", value: px(cg.price).length > 8 ? <span className="long" style={{ "--n": px(cg.price).length } as CSSProperties}>{px(cg.price)}</span> : px(cg.price), note: cgCredit(ids) }] : []),
        ...(cg.mcap || cg.fdv
          ? [{ label: cg.mcap ? "Market cap" : "Fully diluted value", value: money((cg.mcap ?? cg.fdv)!), note: cg.mcap && cg.fdv ? `Fully diluted ${money(cg.fdv)}` : cgCredit(ids) }]
          : []),
        ...(cg.reserve ? [{ label: "Held in pools", value: cg.reserve < 0.01 ? "<$0.01" : money(cg.reserve), note: "This token’s side of them" }] : []),
        ...(info.holders ? [{ label: "Holders", value: int(info.holders), note: info.top10 ? `Top 10 accounts hold ${pct(info.top10 / 100)}` : cgCredit(ids) }] : []),
      ]
    : [{ label: "Market data", value: "None", note: ids.fetchedAt ? "CoinGecko does not list this token" : "CoinGecko is not connected" }];

  const lb = T.arb_count_by_legs;
  const pm = T.arb_value_usd_by_profit_mint;
  const of = (v: number, total: number) => (total > 0 ? v / total : 0);
  const pools = det.pools;
  // The snapshot names the ten largest pools; past them the table shows addresses.
  const named = await loadPools(pools.slice(0, 10).map((p) => p.pool));
  const maxPool = Math.max(...pools.map((p) => p.volume_usd), 0);
  const A = arbs.data?.arbs ?? [];
  const third = move ? 4 : 6;

  return page(
    <>
      <KpiStrip
        items={[
          {
            label: "Leakage per $1,000",
            value: quiet ? "No trades" : ranked ? leak(L) : "Not ranked",
            note: quiet ? "in this window" : !ranked ? "Under the volume floor" : band < 0 ? "No arb recorded" : ctx?.rank != null ? `Ranked ${int(ctx.rank)} of ${int(ctx.arbitraged)} arbitraged tokens` : `Class: ${BAND_NAMES[band]}`,
          },
          { label: "Arb value", value: money(T.arb_value_usd), note: T.arb_count > 0 ? `${int(T.arb_count)} arb${T.arb_count === 1 ? "" : "s"} by ${int(T.unique_searchers)} searcher${T.unique_searchers === 1 ? "" : "s"}` : "No arb recorded" },
          { label: "Non-wash volume", value: money(T.volume_usd), note: T.wash_volume_usd > 0 ? `${money(T.wash_volume_usd)} of wash volume removed` : "No wash volume found" },
          ...market,
        ]}
      />

      <PanelGrid>
        {quiet ? (
          <Panel title="No trades in this window">
            <p className="say">Our data has no swap or arb of this token in the {WNAME[w]} window. Choose a longer window.</p>
          </Panel>
        ) : (
          <>
            <Panel
              title={cs?.length ? "Price, arb value and volume" : "Arb value and volume"}
              hint={
                series.data
                  ? `${cs?.length ? `Price in ${candle.name} candles of the token’s most liquid pool: thin line from low to high, thick from open to close. ` : ""}Arb value and volume in ${int(nb)} bucket${nb === 1 ? "" : "s"} of ${int(series.data.bucket_slots)} slots${each}.`
                  : undefined
              }
              action={
                cs?.length ? (
                  <p className="credit">
                    Price data by{" "}
                    <a className="link" href="https://www.coingecko.com" rel="noopener">
                      CoinGecko
                    </a>
                  </p>
                ) : undefined
              }
            >
              {series.data ? (
                <>
                  {!cs?.length && (
                    <p className="say">{cs ? "CoinGecko has no price candles for this token in this window." : "Price candles from CoinGecko are not available for this window."}</p>
                  )}
                  <SeriesChart buckets={buckets} end={W.end_time} candles={cs ?? []} w={w} />
                  <div className="panel-foot">
                    <div className="tables">
                      {cs && cs.length > 0 && (
                        <Figures
                          label={`Show ${int(cs.length)} price candle${cs.length === 1 ? "" : "s"} as a table`}
                          head={["Candle start, UTC", "Open", "High", "Low", "Close"]}
                          rows={cs.map(([t, ...p]) => [dayTime(t), ...p.map(px)])}
                        />
                      )}
                      <Figures
                        label={`Show ${int(nb)} bucket${nb === 1 ? "" : "s"} as a table`}
                        head={["Bucket start, UTC", "Arb value", "Arbs", "Non-wash volume", "Wash volume", "Leakage per $1,000"]}
                        rows={P.map((p) => [`${dayTime(p.t)}${p.last ? " (filling)" : ""}`, exact(p.a), int(p.n), exact(p.v), exact(p.w), p.l == null ? "No volume" : p.a > 0 ? leak(p.l) : "$0"])}
                      />
                    </div>
                    {cs && cs.length > 0 && cs.length < slots && (
                      <p>
                        {int(cs.length)} of {int(slots)} intervals have a candle. A gap is an interval with no swap in that pool.
                      </p>
                    )}
                  </div>
                </>
              ) : (
                <NotConnected loaded={series} what="this token’s figures per bucket" />
              )}
            </Panel>

            <Panel span={third} title="Leakage" hint="Arb value per $1,000 of non-wash volume, in the Atlas’s five classes.">
              {ranked ? (
                <>
                  <p className="stratum">
                    <i aria-hidden="true" style={{ background: bandVar(band) }} />
                    {band >= 0 ? `Leakage class: ${BAND_NAMES[band]}` : "No arb recorded in the window"}
                  </p>
                  <Ruler l={L} band={band} label={cg?.symbol || name} median={ctx?.median ?? null} />
                  <p className="panel-foot">
                    {exact(T.arb_value_usd)} ÷ {exact(T.volume_usd)} × 1,000 = {leak(L)}
                  </p>
                </>
              ) : (
                <p className="say">
                  {exact(T.volume_usd)} of non-wash volume in {SPAN[w]} is under the ${int(det.volume_floor_usd)} floor. Leakage is not ranked under the floor, because on so little
                  volume a few arbs swing it widely.
                </p>
              )}
            </Panel>

            {move && (
              <Panel span={4} title="When the price moved most" hint={`Share that fell in the ${move.buckets} of ${move.of} buckets with the widest price range, high over low.`}>
                <Split
                  parts={[
                    { label: "Arb value", share: move.arb, arb: true },
                    { label: "Volume", share: move.volume },
                    { label: "Buckets", share: move.buckets / move.of },
                  ]}
                />
                {move.of < nb && <p className="panel-foot">Buckets without a price candle are left out.</p>}
              </Panel>
            )}

            <Panel span={third} className="make-up" title="Routes and profit">
              {T.arb_count > 0 ? (
                <>
                  <Split
                    title="Arbs by route length"
                    parts={[
                      { label: "2 legs", share: of(lb.two, T.arb_count), value: int(lb.two) },
                      { label: "3 legs", share: of(lb.three, T.arb_count), value: int(lb.three) },
                      { label: "4 or more", share: of(lb.four_plus, T.arb_count), value: int(lb.four_plus) },
                    ]}
                  />
                  <Split
                    title="Arb value by the mint the profit was in"
                    parts={[
                      { label: "SOL", share: of(pm.sol, pm.sol + pm.stablecoin), value: money(pm.sol), arb: true },
                      { label: "Stablecoins", share: of(pm.stablecoin, pm.sol + pm.stablecoin), value: money(pm.stablecoin), arb: true },
                    ]}
                  />
                </>
              ) : (
                <p className="say">No arb of this token in the window.</p>
              )}
            </Panel>

            <Panel
              span={6}
              title="Pools by volume"
              hint={`${int(T.pool_count)} pool${T.pool_count === 1 ? "" : "s"} on ${int(T.dex_count)} DEX${T.dex_count === 1 ? "" : "es"}. Volume and swaps include wash trades, which are not split by pool.`}
            >
              <LongTable
                id="pools"
                what="pools"
                head={
                  <tr>
                    <th className="l" scope="col">
                      Pool
                    </th>
                    <th className="l" scope="col">
                      DEX
                    </th>
                    <th className="l" scope="col">
                      Share of volume
                    </th>
                    <th scope="col">Volume</th>
                    <th scope="col">Swaps</th>
                  </tr>
                }
                rows={pools.map((p) => (
                  <tr key={p.pool}>
                    <td className="l c-pool">
                      <span className="addr">
                        {named.has(p.pool) && <span className="pair">{named.get(p.pool)?.name}</span>}
                        <span className="mono" title={p.pool}>
                          {shortKey(p.pool)}
                        </span>
                        <CopyButton text={p.pool} what="pool address" />
                      </span>
                    </td>
                    <td className="l c-dex">{dexName(p.dex)}</td>
                    <td className="l c-share">
                      <div className="share">
                        <div className="bar" aria-hidden="true">
                          <i style={{ width: `${of(p.volume_usd, maxPool) * 100}%` }} />
                        </div>
                        <span>{pct(of(p.volume_usd, traded))}</span>
                      </div>
                    </td>
                    <td className="c-vol" data-label="Volume" title={exact(p.volume_usd)}>
                      {money(p.volume_usd)}
                    </td>
                    <td className="c-swaps" data-label="Swaps">
                      {int(p.swaps)}
                    </td>
                  </tr>
                ))}
              />
            </Panel>
          </>
        )}

        <Panel
          span={quiet ? 12 : 6}
          title="Latest arbs"
          hint={
            A.length
              ? `The ${A.length} most recent, whatever the window. Profit is before transaction fees and tips.`
              : arbs.data
                ? "Our data has no arb of this token."
                : undefined
          }
        >
          {!arbs.data ? (
            <NotConnected loaded={arbs} what="this token’s latest arbs" />
          ) : (
            A.length > 0 && (
              <LongTable
                id="arbs"
                what="arbs"
                head={
                  <tr>
                    <th className="l" scope="col">
                      Time, UTC
                    </th>
                    <th scope="col">Profit</th>
                    <th scope="col">As taken</th>
                    <th scope="col">Legs</th>
                    <th scope="col">Transaction</th>
                  </tr>
                }
                rows={A.map((a) => {
                  const p = PROFIT_MINTS[a.profit_mint];
                  return (
                    <tr key={a.signature}>
                      <td className="l c-time">
                        <time dateTime={a.time}>{dayTimeSec(a.time)}</time>
                      </td>
                      <td className="c-usd">{a.profit_usd >= 0.01 ? exact(a.profit_usd) : "<$0.01"}</td>
                      <td className="c-amt">{p ? `${units(a.profit_atomic, p[1])} ${p[0]}` : `${a.profit_atomic} atomic units of ${shortKey(a.profit_mint)}`}</td>
                      <td className="c-legs" data-label="Legs">
                        {a.legs}
                      </td>
                      <td className="c-tx">
                        <a className="link mono" href={`https://solscan.io/tx/${a.signature}`} rel="noopener" title={a.signature} aria-label={`Transaction ${shortKey(a.signature)} on Solscan`}>
                          {shortKey(a.signature)}
                        </a>
                      </td>
                    </tr>
                  );
                })}
              />
            )
          )}
        </Panel>
      </PanelGrid>
    </>,
    `Arbitrage, volume and pools: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)})${W.partial ? `, partial: ${span(W.covered_seconds)} of ${SPAN[w]} covered` : ""}. ` +
      `Volume excludes wash trades unless a panel says otherwise. Name, logo, market data and price candles: ${cgCredit(ids)}. Type, holders and pool names: CoinGecko.`,
  );
}

export default function TokenPage({ params, searchParams }: { params: Params; searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <TokenBody params={params} searchParams={searchParams} />
    </Suspense>
  );
}
