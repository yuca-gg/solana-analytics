import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { Period } from "@/components/Controls";
import { CsvButton } from "@/components/CsvButton";
import { KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, dayTimeSec, dexName, exact, int, leak, money, pct, pct2, shortKey, span } from "@/format";
import type { Schemas } from "@/lib/atlasApi";
import { type Identities, loadArbSummary, loadIdentities, loadTopArbs, tokenPages } from "@/lib/data";
import { SPAN, WNAME, parseWindow, windowQuery } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { TokenCell } from "../_shell/TokenCell";
import { cgCredit, ident } from "../_shell/ranking";
import { ArbTable } from "./ArbTable";
import { CLASS, classShares, columns, noApp, paid, share, sizeLabel } from "./calc";
import { BACKRUNS, Series, Shares } from "./parts";
import "./page.css";

export const metadata: Metadata = { title: "Arbs" };

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

/// Every arb of the window by its token's class. The one panel about more than the long tail.
function AllArbs({ classes }: { classes: Schemas["TokenClassArbs"][] }) {
  const { total, rows } = classShares(classes);
  const tail = rows[0];
  return (
    <div className="all-arbs">
      <p className="reading">
        <b>{pct2(tail.share)}</b>
        <span>
          of all arb value is on long-tail tokens: <span title={exact(tail.arb_value_usd)}>{money(tail.arb_value_usd)}</span> of <span title={exact(total)}>{money(total)}</span>
        </span>
      </p>
      <table className="tbl classes">
        <caption className="sr-only">Value, share, number and leakage of all arbs by class of token</caption>
        <thead>
          <tr>
            <th className="l" scope="col">
              Class of token
            </th>
            <th className="split" aria-hidden="true" />
            <th scope="col">Share</th>
            <th scope="col">Arb value</th>
            <th scope="col">Arbs</th>
            <th scope="col">Leakage per $1,000</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((c) => {
            const [name, note] = CLASS[c.class];
            return (
              <tr key={c.class}>
                <th scope="row">
                  {name}
                  {note && <small>{note}</small>}
                </th>
                <td className="split" aria-hidden="true">
                  <div className="bar">
                    <i className={c.class === "long_tail" ? undefined : "soft"} style={{ width: `${c.share}%` }} />
                  </div>
                </td>
                <td className="c-share">{pct2(c.share)}</td>
                <td className="c-usd">{exact(c.arb_value_usd)}</td>
                <td className="c-n" data-label="Arbs">
                  {int(c.arb_count)}
                </td>
                <td className="c-leak" data-label="Leakage per $1,000">
                  {c.leakage == null ? <span className="muted">Not recorded</span> : leak(c.leakage)}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

function TopArb({ a, ids, pages, query }: { a: Schemas["TopArb"]; ids: Identities; pages: string[] | null; query: string }) {
  return (
    <tr>
      <td className="l c-tok">
        <TokenCell m={a.mint} id={ident(ids, a.mint)} band={-1} href={!pages || pages.includes(a.mint) ? `/token/${a.mint}${query}` : null} unlisted={ids.fetchedAt != null} />
      </td>
      <td className="c-usd">{exact(a.profit_usd)}</td>
      <td className="c-cost" data-label="Recorded fees and Jito tip">
        {paid(a.cost_usd)}
      </td>
      <td className="l c-route">
        <ol className="route" aria-label="Route">
          {a.route.map((hop, i) => (
            <li key={i}>{dexName(hop.dex)}</li>
          ))}
        </ol>
        {a.route.length < a.legs && (
          <small>
            {a.route.length} of {a.legs} legs identified
          </small>
        )}
      </td>
      <td className="l c-app" data-label={a.trigger_signature ? "App" : undefined}>
        {a.app ?? <span className="muted">{a.trigger_signature ? noApp(a.trigger_route) : "Not a back-run"}</span>}
      </td>
      <td className={`c-dist${a.trigger_distance == null ? " none" : ""}`} data-label="Distance">
        {a.trigger_distance != null ? (
          int(a.trigger_distance)
        ) : (
          <span className="muted">
            <span aria-hidden="true">–</span>
            <span className="sr-only">None</span>
          </span>
        )}
      </td>
      <td className="l c-time">
        <time dateTime={a.time}>{dayTimeSec(a.time)}</time>
      </td>
      <td className="l c-tx">
        <Link className="link mono" href={`/arb/${a.slot}/${a.signature}${query}`} title={a.signature} aria-label={`Details of arb ${shortKey(a.signature)}`}>
          {shortKey(a.signature)}
        </Link>
      </td>
    </tr>
  );
}

async function Arbs({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const [summary, top, pages] = await Promise.all([loadArbSummary(w), loadTopArbs(w), tokenPages()]);
  const d = summary.data;
  const W = d?.window ?? top.data?.window ?? null;
  const ids = await loadIdentities(top.data?.arbs.map((a) => a.mint) ?? []);
  const t = d?.totals;
  const cols = d ? columns(d.series, d.window.end_time) : [];
  const cost = t ? t.base_fee_usd + t.priority_fee_usd + t.jito_tip_usd : 0;

  return (
    <div className="pg-arbs">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Arbs" window={w}>
            <Period
              w={w}
              window={W}
              line={W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC, ${span(W.covered_seconds)} covered` : SPAN[w]}
              live={t ? `${WNAME[w]} window: ${int(t.arb_count)} arbs` : ""}
            />
          </PageHead>

          {!d || !t ? (
            <NotConnected loaded={summary} what="arb data" />
          ) : (
            <>
              <KpiStrip
                items={[
                  { label: "Arb value", value: money(t.arb_value_usd), note: exact(t.arb_value_usd) },
                  { label: "Arbs", value: int(t.arb_count), note: `${int(t.backrun_count)} back-runs` },
                  { label: "Value from back-runs", value: pct(share(t.backrun_value_usd, t.arb_value_usd) / 100), note: exact(t.backrun_value_usd) },
                  { label: "Searchers", value: int(t.unique_searchers), note: "distinct fee payers" },
                  { label: "Tokens", value: int(t.unique_tokens), note: "long tail, with an arb" },
                  { label: "Recorded fees and Jito tips", value: money(cost), note: `${pct2(share(cost, t.arb_value_usd))} of arb value` },
                ]}
              />
              <PanelGrid>
                <Panel
                  title="Long tail’s share of all arb value"
                  hint="This panel counts every arb on Solana in our data. Everything else on the page counts long-tail tokens only. Leakage is arb value per $1,000 of non-wash volume, here with no volume floor."
                >
                  <AllArbs classes={d.by_token_class} />
                </Panel>
                <Panel span={6} title="Arb value over time" hint="A back-run is an arb that followed an identified trade in the same batch of block data.">
                  <Series cols={cols} parts={BACKRUNS} />
                </Panel>
                <Panel span={6} title="Size of the arbs" hint="Arbs grouped by their own profit: how many fall in each band, against how much of the value they hold.">
                  <Shares caption="Share of arbs and share of arb value by profit per arb" what="arbs" band="Profit per arb" bands={d.by_size.map((b) => ({ ...b, label: sizeLabel(b) }))} />
                </Panel>
              </PanelGrid>
              <p className="pointer">
                What arbs paid and how soon back-runs land are on{" "}
                <Link className="link" href={`/landing${windowQuery(w)}`}>
                  How arbs land
                </Link>
                ; the accounts behind them are on{" "}
                <Link className="link" href={`/searchers${windowQuery(w)}`}>
                  Searchers
                </Link>
                .
              </p>
            </>
          )}

          {top.data ? (
            <PanelGrid>
              <Panel
                title="Largest arbs"
                hint="Profit before costs. Tips sent to other accounts are not recorded. App and distance describe the trade a back-run followed; distance 1 is the next transaction."
                action={
                  <CsvButton
                    file={`atlas-arbs-${w}.csv`}
                    what="the largest arbs"
                    head={["signature", "slot", "time", "mint", "token_name", "token_symbol", "profit_usd", "recorded_cost_usd", "legs", "route", "app", "trigger_route", "trigger_distance", "trigger_signature", "leader_client"]}
                    rows={top.data.arbs.map((a) => {
                      const id = ids.byMint.get(a.mint);
                      return [a.signature, a.slot, a.time, a.mint, id?.name ?? null, id?.symbol ?? null, a.profit_usd, a.cost_usd, a.legs, a.route.map((h) => dexName(h.dex)).join(" > "), a.app, a.trigger_route, a.trigger_distance, a.trigger_signature, a.client];
                    })}
                  />
                }
              >
                <ArbTable
                  id="top-arbs"
                  shown={20}
                  what="arbs"
                  head={
                    <>
                      <caption className="sr-only">The window&rsquo;s largest arbs, highest profit first</caption>
                      <thead>
                        <tr>
                          <th className="l" scope="col">
                            Token
                          </th>
                          <th scope="col">Profit</th>
                          <th scope="col">
                            Recorded fees
                            <br />
                            and Jito tip
                          </th>
                          <th className="l" scope="col">
                            Route
                          </th>
                          <th className="l" scope="col">
                            App
                          </th>
                          <th scope="col">Distance</th>
                          <th className="l" scope="col">
                            Time, UTC
                          </th>
                          <th className="l" scope="col">
                            Details
                          </th>
                        </tr>
                      </thead>
                    </>
                  }
                  rows={top.data.arbs.map((a) => (
                    <TopArb key={a.signature} a={a} ids={ids} pages={pages} query={windowQuery(w)} />
                  ))}
                />
              </Panel>
            </PanelGrid>
          ) : (
            d && <NotConnected loaded={top} what="data on the largest arbs" />
          )}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Arbs: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}), long-tail tokens only, except the share of all arb value. Token classes: CoinGecko. Names and logos: ${cgCredit(ids)}.`
            : "Arbs: our data."
        }
      />
    </div>
  );
}

export default function ArbsPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Arbs searchParams={searchParams} />
    </Suspense>
  );
}
