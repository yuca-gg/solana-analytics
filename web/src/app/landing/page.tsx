import type { Metadata } from "next";
import { Suspense } from "react";
import { Period } from "@/components/Controls";
import { KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, exact, int, money, pct, pct2, span } from "@/format";
import type { Schemas } from "@/lib/atlasApi";
import { loadLanding } from "@/lib/data";
import { SPAN, WNAME, parseWindow } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { type Parts, costLabel, distanceLabel, landingColumns, share, sizeLabel } from "../arbs/calc";
import { Keys, Pairs, Series, Shares, type Side } from "../arbs/parts";
import "../arbs/page.css";
import "./page.css";

export const metadata: Metadata = {
  title: "How arbs land",
  description: "Long-tail Solana arbs with and without a recorded Jito tip: their number, value, size and distance, and what they paid.",
};

type SearchParams = Promise<Record<string, string | string[] | undefined>>;
type Landing = Schemas["ArbLandingResponse"];
type Split = Schemas["ArbSplit"];

const WITH = "Recorded Jito tip";
const WITHOUT = "No recorded Jito tip";
const TIPS: Parts = { whole: "Arb value", first: WITH, rest: WITHOUT, colors: ["var(--arb)", "var(--arb-soft)"] };
const COSTS: Parts = { whole: "Fees and tips", first: "Priority fees", rest: "Jito tips", colors: ["var(--qty)", "var(--qty-soft)"] };

const perArb = (s: Split) => exact(s.arb_count > 0 ? s.arb_value_usd / s.arb_count : 0);

/// What each group's transactions paid, as a percent of the value that group took.
function Paid({ d }: { d: Landing }) {
  const { tipped, untipped } = d;
  const of = (usd: number, s: Split): Side => (s.arb_value_usd > 0 ? [share(usd, s.arb_value_usd), money(usd)] : null);
  const rows: [string, number, number | null][] = [
    ["Jito tips", tipped.jito_tips_usd, null],
    ["Priority fees", tipped.priority_fees_usd, untipped.priority_fees_usd],
    ["Base fees", tipped.base_fees_usd, untipped.base_fees_usd],
    ["All three", tipped.jito_tips_usd + tipped.priority_fees_usd + tipped.base_fees_usd, untipped.priority_fees_usd + untipped.base_fees_usd],
  ];
  return (
    <Pairs
      value={false}
      caption="Recorded fees and Jito tips as a share of arb value, for arbs with and without a recorded Jito tip"
      heads={[WITH, "Share of value", WITHOUT]}
      rows={rows.map(([label, a, b]) => ({ label, left: of(a, tipped), right: b == null ? null : of(b, untipped) }))}
    />
  );
}

function Sizes({ bands }: { bands: Landing["by_size"] }) {
  return (
    <table className="tbl few sizes">
      <caption className="sr-only">Arbs with a recorded Jito tip and recorded cost, by profit per arb</caption>
      <thead>
        <tr>
          <th className="l" scope="col">
            Profit per arb
          </th>
          <th className="split" aria-hidden="true" />
          <th scope="col">
            Value with
            <br />a tip
          </th>
          <th scope="col">
            Arbs with
            <br />a tip
          </th>
          <th scope="col">
            Cost, share
            <br />
            of value
          </th>
        </tr>
      </thead>
      <tbody>
        {bands.map((b) => {
          const value = b.tipped.arb_value_usd + b.untipped.arb_value_usd;
          const arbs = b.tipped.arb_count + b.untipped.arb_count;
          const part = share(b.tipped.arb_value_usd, value);
          return (
            <tr key={b.min_usd}>
              <th scope="row">{sizeLabel(b)}</th>
              {arbs === 0 ? (
                <td className="muted" colSpan={4}>
                  No arbs
                </td>
              ) : (
                <>
                  <td className="split" aria-hidden="true">
                    <div className="bar">
                      {part > 0 && <i style={{ width: `${part}%` }} />}
                      {part < 100 && <i className="soft" style={{ width: `${100 - part}%` }} />}
                    </div>
                  </td>
                  <td title={`${exact(b.tipped.arb_value_usd)} of ${exact(value)}`}>{pct2(part)}</td>
                  <td title={`${int(b.tipped.arb_count)} of ${int(arbs)}`}>{pct2(share(b.tipped.arb_count, arbs))}</td>
                  <td title={exact(b.cost_usd)}>{pct2(share(b.cost_usd, value))}</td>
                </>
              )}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

async function HowArbsLand({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const loaded = await loadLanding(w);
  const d = loaded.data;
  const W = d?.window ?? null;
  const arbs = d ? d.tipped.arb_count + d.untipped.arb_count : 0;
  const value = d ? d.tipped.arb_value_usd + d.untipped.arb_value_usd : 0;
  const cost = d ? d.tipped.jito_tips_usd + d.tipped.priority_fees_usd + d.tipped.base_fees_usd + d.untipped.priority_fees_usd + d.untipped.base_fees_usd : 0;

  return (
    <div className="pg-arbs pg-landing">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="How arbs land" window={w}>
            <Period
              w={w}
              window={W}
              line={W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC, ${span(W.covered_seconds)} covered` : SPAN[w]}
              live={d ? `${WNAME[w]} window: ${pct(share(d.untipped.arb_value_usd, value) / 100)} of arb value has no recorded Jito tip` : ""}
            />
          </PageHead>

          {!d ? (
            <NotConnected loaded={loaded} what="data on how arbs land" />
          ) : (
            <>
              <KpiStrip
                items={[
                  { label: "Value with no recorded Jito tip", value: pct(share(d.untipped.arb_value_usd, value) / 100), note: `${money(d.untipped.arb_value_usd)} of ${money(value)}` },
                  { label: "Arbs with a recorded Jito tip", value: pct(share(d.tipped.arb_count, arbs) / 100), note: `${int(d.tipped.arb_count)} of ${int(arbs)}` },
                  { label: "Recorded Jito tips", value: money(d.tipped.jito_tips_usd), note: `${pct2(share(d.tipped.jito_tips_usd, d.tipped.arb_value_usd))} of the value of the arbs that paid them` },
                  { label: "Recorded fees and Jito tips", value: money(cost), note: `${pct2(share(cost, value))} of all arb value` },
                  { label: "Arbs at a loss", value: int(d.at_a_loss.arb_count), note: `${pct2(share(d.at_a_loss.arb_count, arbs))} of arbs cost more than they made, by ${money(d.at_a_loss.loss_usd)} in all` },
                ]}
              />
              <PanelGrid>
                <Panel
                  span={6}
                  title="With and without a recorded Jito tip"
                  hint="Only tips paid to Jito are recorded. An arb with no recorded Jito tip may have paid another service that our data does not show."
                >
                  <Shares
                    caption="Share of arbs and share of arb value, with and without a recorded Jito tip"
                    what="arbs"
                    band="Jito tip"
                    bands={[
                      { ...d.tipped, label: "Recorded" },
                      { ...d.untipped, label: "Not recorded" },
                    ]}
                  />
                  <div className="panel-foot">
                    <p>
                      Average profit per arb: {perArb(d.tipped)} with a recorded Jito tip, {perArb(d.untipped)} without.
                    </p>
                  </div>
                </Panel>
                <Panel span={6} title="What they paid" hint="Recorded cost of each group as a share of the arb value it took. Arb value is before costs.">
                  <Paid d={d} />
                </Panel>
                <Panel title="Arb value over time by recorded Jito tip" hint="Value of the arbs that landed in each period, with and without a recorded Jito tip.">
                  <Series cols={landingColumns(d.series, d.window.end_time, (p) => [p.tipped.arb_value_usd, p.untipped.arb_value_usd])} parts={TIPS} />
                </Panel>
                <Panel title="Priority fees and Jito tips over time" hint="What the same arbs paid in each period. Base fees are left out.">
                  <Series cols={landingColumns(d.series, d.window.end_time, (p) => [p.priority_fees_usd, p.jito_tips_usd])} parts={COSTS} />
                </Panel>
                <Panel span={6} title="Jito tips and cost by size of arb" hint="For arbs of each size: the share of their value and number with a recorded Jito tip, and what they paid in fees and Jito tips against what they made.">
                  <Keys parts={TIPS} />
                  <Sizes bands={d.by_size} />
                </Panel>
                <Panel span={6} title="Cost as a share of profit" hint="Arbs grouped by how much of their own profit went to recorded fees and Jito tips. From 100%, the arb cost as much as it made or more.">
                  <Shares caption="Share of arbs and share of arb value by recorded cost as a share of profit" what="arbs" band="Cost / profit" bands={d.by_cost_share.map((b) => ({ ...b, label: costLabel(b) }))} />
                </Panel>
                <Panel span={6} title="How soon back-runs land" hint="Non-vote transactions from the trade to its back-run, in the same batch of block data.">
                  <Shares
                    caption="Share of back-runs and share of their value by distance from the trigger"
                    what="back-runs"
                    band="Distance"
                    bands={d.by_distance.map((b) => ({ label: distanceLabel(b), arb_count: b.tipped.arb_count + b.untipped.arb_count, arb_value_usd: b.tipped.arb_value_usd + b.untipped.arb_value_usd }))}
                  />
                </Panel>
                <Panel span={6} title="Jito tips by distance" hint="At each distance from the trade, the share of back-runs and of their value with a recorded Jito tip.">
                  <Pairs
                    caption="Share of back-runs and of their value with a recorded Jito tip, by distance from the trigger"
                    heads={["Back-runs with a tip", "Distance", "Value with a tip"]}
                    rows={d.by_distance.map((b) => {
                      const n = b.tipped.arb_count + b.untipped.arb_count;
                      const v = b.tipped.arb_value_usd + b.untipped.arb_value_usd;
                      return {
                        label: distanceLabel(b),
                        left: n > 0 ? [share(b.tipped.arb_count, n), int(b.tipped.arb_count)] : null,
                        right: v > 0 ? [share(b.tipped.arb_value_usd, v), money(b.tipped.arb_value_usd)] : null,
                      };
                    })}
                  />
                </Panel>
              </PanelGrid>
            </>
          )}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Arbs, fees and Jito tips: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}), long-tail tokens only. Tips to accounts other than Jito’s are not recorded.`
            : "Arbs, fees and Jito tips: our data."
        }
      />
    </div>
  );
}

export default function LandingPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <HowArbsLand searchParams={searchParams} />
    </Suspense>
  );
}
