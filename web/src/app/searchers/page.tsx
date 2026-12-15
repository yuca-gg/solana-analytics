import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { Period } from "@/components/Controls";
import { CopyButton } from "@/components/CopyButton";
import { CsvButton } from "@/components/CsvButton";
import { KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, dexName, exact, int, money, pct, pct2, shortKey, span } from "@/format";
import type { Schemas } from "@/lib/atlasApi";
import { type Identities, loadArbSummary, loadIdentities, loadSearchers, tokenPages } from "@/lib/data";
import { SPAN, WNAME, parseWindow, windowQuery } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { cgCredit, ident } from "../_shell/ranking";
import { ArbTable } from "../arbs/ArbTable";
import { paid, share, tipHabits, toHalf } from "../arbs/calc";
import { Pairs } from "../arbs/parts";
import { OpenRow } from "./OpenRow";
import "../arbs/page.css";
import "./page.css";

export const metadata: Metadata = {
  title: "Searchers",
  description: "The accounts that take the most arb value from long-tail Solana tokens, the programs they run, and the tokens and DEXes they work on.",
};

type SearchParams = Promise<Record<string, string | string[] | undefined>>;
type Row = Schemas["SearcherListResponse"]["searchers"][number];

/// What the rows say where the arbs ran no recorded program of their own.
const NO_PROGRAM = "No program of its own";

const Address = ({ address, what }: { address: string; what: string }) => (
  <div className="who">
    <a className="link mono" href={`https://solscan.io/account/${address}`} rel="noopener" title={address} aria-label={`${what} ${shortKey(address)} on Solscan`}>
      {shortKey(address)}
    </a>
    <CopyButton text={address} what={`${what.toLowerCase()} ${shortKey(address)}`} />
  </div>
);

const Concentration = ({ shares }: { shares: Schemas["SearcherShare"][] }) => (
  <ol className="conc">
    {shares.map((s) => (
      <li key={s.top}>
        <span>Top {s.top}</span>
        <b>{pct2(s.arb_value_share)}</b>
        <div aria-hidden="true">
          <i style={{ height: `${s.arb_value_share}%` }} />
        </div>
      </li>
    ))}
  </ol>
);

function Searcher({ s, rank, ids, pages, query }: { s: Row; rank: number; ids: Identities; pages: string[] | null; query: string }) {
  return (
    <OpenRow
      columns={9}
      what={`searcher ${shortKey(s.address)}`}
      cells={
        <>
          <td className="c-rank">{rank}</td>
          <th className="c-who" scope="row">
            <Address address={s.address} what="Address" />
          </th>
          <td className="c-usd">{exact(s.arb_value_usd)}</td>
          <td data-label="Share of long-tail value">{pct2(s.arb_value_share)}</td>
          <td data-label="Long-tail arbs">{int(s.arb_count)}</td>
          <td data-label="Value from back-runs" title={exact(s.backrun_value_usd)}>
            {pct2(share(s.backrun_value_usd, s.arb_value_usd))}
          </td>
          <td data-label="Arbs with a recorded Jito tip">{pct2(s.tipped_arb_share)}</td>
          <td data-label="Long-tail tokens">{int(s.token_count)}</td>
          <td data-label="Long tail’s part of all its arbs" title={`${exact(s.arb_value_usd)} of ${exact(s.all_arb_value_usd)}`}>
            {pct2(share(s.arb_value_usd, s.all_arb_value_usd))}
          </td>
        </>
      }
    >
      <dl>
        <div>
          <dt>Program with the most value</dt>
          <dd>{s.program ? <Address address={s.program} what="Program" /> : NO_PROGRAM}</dd>
        </div>
        <div>
          <dt>Tokens with the most value</dt>
          <dd>
            <ol>
              {s.top_tokens.map((t) => {
                const name = ident(ids, t.mint)?.[1] || shortKey(t.mint);
                return (
                  <li key={t.mint}>
                    {!pages || pages.includes(t.mint) ? (
                      <Link className="link" href={`/token/${t.mint}${query}`} title={t.mint}>
                        {name}
                      </Link>
                    ) : (
                      <span title={t.mint}>{name}</span>
                    )}
                    <span>{exact(t.arb_value_usd)}</span>
                  </li>
                );
              })}
            </ol>
          </dd>
        </div>
        <div>
          <dt>DEXes with the most value</dt>
          <dd>
            <ol>
              {s.top_dexes.map((x) => (
                <li key={x.dex}>
                  <span>{dexName(x.dex)}</span>
                  <span>{exact(x.arb_value_usd)}</span>
                </li>
              ))}
            </ol>
          </dd>
        </div>
        <div>
          <dt>Recorded fees and Jito tips</dt>
          <dd>{paid(s.cost_usd)}</dd>
          <dt>Value of all its arbs, other tokens included</dt>
          <dd>{exact(s.all_arb_value_usd)}</dd>
        </div>
      </dl>
    </OpenRow>
  );
}

function Programs({ programs }: { programs: Schemas["SearcherListResponse"]["programs"] }) {
  const max = Math.max(...programs.map((p) => p.arb_value_usd));
  return (
    <ArbTable
      id="programs"
      shown={10}
      what="programs"
      head={
        <>
          <caption className="sr-only">The programs with the most long-tail arb value, highest first</caption>
          <thead>
            <tr>
              <th className="l" scope="col">
                Program
              </th>
              <th className="split" aria-hidden="true" />
              <th scope="col">Arb value</th>
              <th scope="col">Share</th>
              <th scope="col">Arbs</th>
              <th scope="col">
                From
                <br />
                back-runs
              </th>
              <th scope="col">
                Recorded fees
                <br />
                and Jito tips
              </th>
              <th scope="col">Searchers</th>
            </tr>
          </thead>
        </>
      }
      rows={programs.map((p) => (
        <tr key={p.program}>
          <th className="c-who" scope="row">
            {p.program ? <Address address={p.program} what="Program" /> : NO_PROGRAM}
          </th>
          <td className="split" aria-hidden="true">
            <div className="bar">
              <i style={{ width: `${share(p.arb_value_usd, max)}%` }} />
            </div>
          </td>
          <td className="c-usd">{exact(p.arb_value_usd)}</td>
          <td data-label="Share of long-tail value">{pct2(p.arb_value_share)}</td>
          <td data-label="Arbs">{int(p.arb_count)}</td>
          <td data-label="Value from back-runs" title={exact(p.backrun_value_usd)}>
            {pct2(share(p.backrun_value_usd, p.arb_value_usd))}
          </td>
          <td data-label="Recorded fees and Jito tips">{paid(p.cost_usd)}</td>
          <td data-label="Searchers">{int(p.searcher_count)}</td>
        </tr>
      ))}
    />
  );
}

async function Searchers({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const [loaded, summary, pages] = await Promise.all([loadSearchers(w), loadArbSummary(w), tokenPages()]);
  const d = loaded.data;
  const W = d?.window ?? null;
  const ids = await loadIdentities(d?.searchers.flatMap((s) => s.top_tokens.map((t) => t.mint)) ?? []);
  const conc = summary.data?.searcher_concentration;
  const half = d && toHalf(d.searchers);
  const program = d?.programs.find((p) => p.program != null);
  const habits = d ? tipHabits(d.searchers) : [];
  const listed = d?.searchers.length ?? 0;
  const listedValue = habits.reduce((s, h) => s + h.value, 0);

  return (
    <div className="pg-arbs pg-searchers">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Searchers" window={w}>
            <Period
              w={w}
              window={W}
              line={W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC, ${span(W.covered_seconds)} covered` : SPAN[w]}
              live={d ? `${WNAME[w]} window: ${int(d.searcher_count)} searchers` : ""}
            />
          </PageHead>

          {!d ? (
            <NotConnected loaded={loaded} what="data on searchers" />
          ) : listed === 0 ? (
            <div className="notice">
              <h2>No arbs in this window</h2>
              <p>No long-tail arb was recorded, so there is no searcher to list. Choose a longer window above.</p>
            </div>
          ) : (
            <>
              <KpiStrip
                items={[
                  { label: "Searchers", value: int(d.searcher_count), note: "Distinct fee payers" },
                  { label: "Programs", value: int(d.program_count), note: "Run by long-tail arbs" },
                  { label: "Largest searcher", value: pct(d.searchers[0].arb_value_share / 100), note: `${money(d.searchers[0].arb_value_usd)} of arb value` },
                  { label: "Searchers with half the value", value: half ?? `Over ${listed}`, note: "Counting from the largest" },
                  ...(program ? [{ label: "Largest program", value: pct(program.arb_value_share / 100), note: `${money(program.arb_value_usd)} of arb value` }] : []),
                ]}
              />
              <PanelGrid>
                {conc && (
                  <Panel span={6} title="Concentration among searchers" hint={`Cumulative share of arb value of the top searchers, out of ${int(d.searcher_count)}.`}>
                    <Concentration shares={conc} />
                  </Panel>
                )}
                <Panel
                  span={conc ? 6 : 12}
                  title="Jito tips among top searchers"
                  hint={`The ${listed} largest searchers, grouped by the share of their arbs with a recorded Jito tip. Tips to other accounts are not recorded.`}
                >
                  <Pairs
                    caption="Share of the top searchers and of their arb value, by how many of their arbs have a recorded Jito tip"
                    heads={["Share of searchers", "Arbs with a tip", "Share of value"]}
                    rows={habits.map((h) => ({ label: h.label, left: [share(h.count, listed), int(h.count)], right: [share(h.value, listedValue), money(h.value)] }))}
                  />
                </Panel>
                <Panel
                  title="Top searchers"
                  hint="A searcher is the account that paid the arb’s fees, and one operator may run several. Arb value is before costs. Only tips to Jito are recorded. Open Details for a searcher’s program, tokens, DEXes and costs."
                  action={
                    <CsvButton
                      file={`atlas-searchers-${w}.csv`}
                      what="searchers"
                      head={["address", "arb_value_usd", "arb_value_share_percent", "arb_count", "backrun_value_usd", "recorded_cost_usd", "tipped_arb_share_percent", "token_count", "all_arb_value_usd", "program", "top_tokens", "top_dexes"]}
                      rows={d.searchers.map((s) => [s.address, s.arb_value_usd, s.arb_value_share, s.arb_count, s.backrun_value_usd, s.cost_usd, s.tipped_arb_share, s.token_count, s.all_arb_value_usd, s.program ?? NO_PROGRAM, s.top_tokens.map((t) => t.mint).join(" "), s.top_dexes.map((x) => dexName(x.dex)).join(", ")])}
                    />
                  }
                >
                  <ArbTable
                    id="top-searchers"
                    shown={10}
                    what="searchers"
                    head={
                      <>
                        <caption className="sr-only">The searchers with the most long-tail arb value, highest first</caption>
                        <thead>
                          <tr>
                            <th scope="col">
                              <span aria-hidden="true">#</span>
                              <span className="sr-only">Rank</span>
                            </th>
                            <th className="l" scope="col">
                              Searcher
                            </th>
                            <th scope="col">
                              Long-tail
                              <br />
                              arb value
                            </th>
                            <th scope="col">
                              Share of
                              <br />
                              long-tail value
                            </th>
                            <th scope="col">
                              Long-tail
                              <br />
                              arbs
                            </th>
                            <th scope="col">
                              Value from
                              <br />
                              back-runs
                            </th>
                            <th scope="col">
                              Arbs with a
                              <br />
                              Jito tip
                            </th>
                            <th scope="col">
                              Long-tail
                              <br />
                              tokens
                            </th>
                            <th scope="col">
                              Long tail&rsquo;s part
                              <br />
                              of all its arbs
                            </th>
                            <th>
                              <span className="sr-only">Details</span>
                            </th>
                          </tr>
                        </thead>
                      </>
                    }
                    rows={d.searchers.map((s, i) => (
                      <Searcher key={s.address} s={s} rank={i + 1} ids={ids} pages={pages} query={windowQuery(w)} />
                    ))}
                  />
                </Panel>
                <Panel
                  title="Programs"
                  hint="The program that called the DEXes in each arb. An arb with no program of its own nearly always called a public router, such as Jupiter, or the DEXes directly."
                  action={
                    <CsvButton
                      file={`atlas-programs-${w}.csv`}
                      what="programs"
                      head={["program", "arb_value_usd", "arb_value_share_percent", "arb_count", "backrun_value_usd", "recorded_cost_usd", "searcher_count"]}
                      rows={d.programs.map((p) => [p.program ?? NO_PROGRAM, p.arb_value_usd, p.arb_value_share, p.arb_count, p.backrun_value_usd, p.cost_usd, p.searcher_count])}
                    />
                  }
                >
                  <Programs programs={d.programs} />
                </Panel>
              </PanelGrid>
            </>
          )}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Searchers and programs: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}), long-tail tokens only, except the value of all a searcher’s arbs. Token names: ${cgCredit(ids)}.`
            : "Searchers and programs: our data."
        }
      />
    </div>
  );
}

export default function SearchersPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Searchers searchParams={searchParams} />
    </Suspense>
  );
}
