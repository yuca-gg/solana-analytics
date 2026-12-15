import type { Metadata } from "next";
import Link from "next/link";
import { type CSSProperties, Suspense } from "react";
import { KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, exact, floorTxt, fmt, int, leak, money, pct2, span } from "@/format";
import { loadApps, loadIdentities, tokenPages } from "@/lib/data";
import { SPAN, WNAME, parseWindow, windowQuery } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { TokenCell } from "../_shell/TokenCell";
import { cgCredit, ident } from "../_shell/ranking";
import { type App, MIN_SHARE, summarize } from "./apps";
import "./page.css";

export const metadata: Metadata = {
  title: "Trading apps",
  description: "Long-tail volume per Solana trading app, and the value its trades left to back-runs.",
};

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

/// The API sends five tokens per app; two fit beside the figures with their names whole.
const TOKENS = 2;

const points = (v: number) => `${fmt({ signDisplay: "exceptZero", minimumFractionDigits: 1, maximumFractionDigits: 1 }, v).replace("-", "−")} pts`;
const width = (v: number, max: number): CSSProperties => ({ width: `${max > 0 ? (v / max) * 100 : 0}%` });

/// Where the apps a chart leaves out are.
const Rest = ({ n }: { n: number }) =>
  n > 0 && (
    <div className="panel-foot">
      {n} {n === 1 ? "app" : "apps"} under {MIN_SHARE}% of volume {n === 1 ? "is" : "are"} only in the table below.
    </div>
  );

function Shares({ apps }: { apps: readonly App[] }) {
  const max = Math.max(...apps.flatMap((a) => [a.volume_share, a.backrun_value_share]));
  return (
    <>
      <ul className="keys" aria-hidden="true">
        <li>
          <i className="qty" /> Share of volume
        </li>
        <li>
          <i className="arb" /> Share of back-run value
        </li>
        <li className="end">Difference</li>
      </ul>
      <ul className="shares">
        {apps.map((a) => {
          const d = a.backrun_value_share - a.volume_share;
          return (
            <li key={a.app}>
              <b>{a.app}</b>
              <div className="pair">
                <div>
                  <i className="qty" style={width(a.volume_share, max)} />
                  <span>
                    <span className="sr-only">Share of volume </span>
                    {pct2(a.volume_share)}
                  </span>
                </div>
                <div>
                  <i className="arb" style={width(a.backrun_value_share, max)} />
                  <span>
                    <span className="sr-only">Share of back-run value </span>
                    {pct2(a.backrun_value_share)}
                  </span>
                </div>
              </div>
              <span className={d > 0 ? "diff over" : "diff"}>
                <span className="sr-only">Difference </span>
                {points(d)}
              </span>
            </li>
          );
        })}
      </ul>
    </>
  );
}

function Rates({ rated, unrated, rate, floor }: { rated: readonly (App & { leakage_rate: number })[]; unrated: readonly App[]; rate: number; floor: number }) {
  const max = Math.max(rate, ...rated.map((a) => a.leakage_rate));
  return (
    <>
      <ul className="keys">
        <li>
          <i className="ref" />
          <span>
            All apps together <b>{leak(rate)}</b>
          </span>
        </li>
      </ul>
      <ul className="rates" style={{ "--ref": max > 0 ? rate / max : 0 } as CSSProperties}>
        {rated.map((a) => (
          <li key={a.app}>
            <b>{a.app}</b>
            <div className="track">
              <i className="arb" style={width(a.leakage_rate, max)} />
            </div>
            <span className="num">{leak(a.leakage_rate)}</span>
          </li>
        ))}
      </ul>
      {unrated.length > 0 && (
        <div className="panel-foot">
          No rate for {unrated.map((a) => a.app).join(", ")}: under {floorTxt(floor)} of volume in this window, too little for a stable rate.
        </div>
      )}
    </>
  );
}

async function Apps({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const [loaded, pages] = await Promise.all([loadApps(w), tokenPages()]);
  const d = loaded.data;
  const W = d?.window ?? null;
  const apps = d?.apps ?? [];
  const s = summarize(apps);
  const ids = await loadIdentities(apps.flatMap((a) => a.top_tokens.slice(0, TOKENS).map((t) => t.mint)));
  const href = (m: string) => (pages && !pages.includes(m) ? null : `/token/${m}${windowQuery(w)}`);
  const small = apps.length - s.charted.length;

  return (
    <div className="pg-apps">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Trading apps" window={w}>
            <p>
              {W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC` : SPAN[w]}
            </p>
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
              {`${WNAME[w]} window: ${apps.length} apps`}
            </p>
          </PageHead>

          {!d || !W ? (
            <NotConnected loaded={loaded} what="data by trading app" />
          ) : apps.length === 0 || s.rate == null ? (
            <div className="notice">
              <h2>No app trades in this window</h2>
              <p>No long-tail trade paid a known app&rsquo;s fee wallet in the last {SPAN[w]}. Choose a longer window.</p>
            </div>
          ) : (
            <>
              <KpiStrip
                items={[
                  { label: "App volume", value: money(s.volume), note: `${exact(s.volume)}, ${apps.length} apps` },
                  { label: "Back-run value left by app trades", value: money(s.value), note: exact(s.value) },
                  { label: "Back-runs of app trades", value: int(s.backruns), note: `after ${int(s.trades)} trades` },
                  { label: "Back-run value attributed to an app", value: pct2(d.attributed_backrun_share), note: "of the window’s long-tail back-run value" },
                ]}
              />
              <p className="scope">
                A trade belongs to an app when its transaction paid that app&rsquo;s fee wallet, so trades where no fee was paid are not counted. Back-run value is what
                those trades left in the pools for the back-runs that followed in the same batch of block data.{" "}
                <Link className="link" href="/methodology">
                  How arb value is measured
                </Link>
              </p>
              <PanelGrid>
                <Panel span={7} title="Share of volume against share of back-run value" hint={`Each bar is a percentage of the listed apps’ total, largest volume first. The listed apps’ trades account for ${pct2(d.attributed_backrun_share)} of the window’s long-tail back-run value.`}>
                  <Shares apps={s.charted} />
                  <Rest n={small} />
                </Panel>
                <Panel span={5} title="Back-run value per $1,000 of app volume" hint="Back-runs only, so not comparable with a token’s leakage, which counts every arb.">
                  <Rates rated={s.rated} unrated={s.unrated} rate={s.rate} floor={d.volume_floor_usd} />
                  <Rest n={small} />
                </Panel>
                <Panel title="Every app" hint={`A transaction that trades two tokens counts as two trades; one that paid two apps counts for neither. The tokens are the ${TOKENS} with the most back-run value after an app’s trades; a back-run’s token can differ from the one traded. “Under floor” is less than ${floorTxt(d.volume_floor_usd)} of volume, too little for a stable rate.`}>
                  <table className="tbl">
                    <caption className="sr-only">
                      Long-tail trades, volume and back-run value by trading app, {SPAN[w]} to {dayTime(W.end_time)} UTC, sorted by volume
                    </caption>
                    <thead>
                      <tr>
                        <th scope="col" className="l">App</th>
                        <th scope="col">Trades</th>
                        <th scope="col">Volume</th>
                        <th scope="col">Back-runs</th>
                        <th scope="col">Back-run value</th>
                        <th scope="col">Per $1,000</th>
                        <th scope="col" className="tokens l">
                          Tokens of the back-runs
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {apps.map((a) => (
                        <tr key={a.app}>
                          <th scope="row">{a.app}</th>
                          <td data-label="Trades">{int(a.trades)}</td>
                          <td data-label="Volume" title={exact(a.volume_usd)}>
                            {money(a.volume_usd)}
                          </td>
                          <td data-label="Back-runs">{int(a.backrun_count)}</td>
                          <td data-label="Back-run value" title={exact(a.backrun_value_usd)}>
                            {money(a.backrun_value_usd)}
                          </td>
                          <td data-label="Per $1,000">{a.leakage_rate == null ? <span className="muted">Under floor</span> : leak(a.leakage_rate)}</td>
                          <td className="tokens l">
                            {a.top_tokens.length === 0 ? (
                              <span className="muted">None</span>
                            ) : (
                              <ul>
                                {a.top_tokens.slice(0, TOKENS).map((t) => (
                                  <li key={t.mint}>
                                    <TokenCell m={t.mint} id={ident(ids, t.mint)} band={-1} href={href(t.mint)} unlisted />
                                    <span title={exact(t.arb_value_usd)}>{money(t.arb_value_usd)}</span>
                                  </li>
                                ))}
                              </ul>
                            )}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                    <tfoot>
                      <tr>
                        <th scope="row" className="l">All apps</th>
                        <td data-label="Trades">{int(s.trades)}</td>
                        <td data-label="Volume" title={exact(s.volume)}>
                          {money(s.volume)}
                        </td>
                        <td data-label="Back-runs">{int(s.backruns)}</td>
                        <td data-label="Back-run value" title={exact(s.value)}>
                          {money(s.value)}
                        </td>
                        <td data-label="Per $1,000">{leak(s.rate)}</td>
                        <td className="tokens" />
                      </tr>
                    </tfoot>
                  </table>
                </Panel>
              </PanelGrid>
            </>
          )}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Trades, volume and back-runs: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}). Names, symbols and logos: ${cgCredit(ids)}.`
            : "Trades, volume and back-runs: our data. Names, symbols and logos: CoinGecko."
        }
      />
    </div>
  );
}

export default function AppsPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Apps searchParams={searchParams} />
    </Suspense>
  );
}
