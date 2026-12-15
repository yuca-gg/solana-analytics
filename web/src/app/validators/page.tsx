import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { Period } from "@/components/Controls";
import { KpiStrip } from "@/components/KpiStrip";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, exact, int, money, pct, shortKey, span } from "@/format";
import { loadValidators } from "@/lib/data";
import { SPAN, WNAME, parseWindow } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { type Dot, RateChart } from "./RateChart";
import { type Row, ValidatorTable } from "./ValidatorTable";
import { MIN_SLOTS, type Validator, byRegion, bySlots, countryOf, holdingHalf, slotsOf, valueOf } from "./calc";
import "./page.css";

export const metadata: Metadata = { title: "Arb value by validator" };

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

const KEYS = (
  <ul className="keys">
    <li>
      <i className="k-slots" />
      Leader slots
    </li>
    <li>
      <i className="k-value" />
      Arb value
    </li>
  </ul>
);

/// The same total split two ways: each row's part of the slots over its part of the arb value.
const Pair = ({ slots, value, max }: { slots: number; value: number; max: number }) => (
  <div className="pair" aria-hidden="true">
    <i style={{ width: `${(slots / max) * 100}%` }} />
    <i className="v" style={{ width: `${(value / max) * 100}%` }} />
  </div>
);

function Regions({ vs, slots }: { vs: Validator[]; slots: number }) {
  const rows = byRegion(vs, 12);
  const max = Math.max(...rows.flatMap((r) => [r.share, r.slots / slots]));
  return (
    <>
      {KEYS}
      <table className="tbl places">
        <caption className="sr-only">Leaders, leader slots and arb value by region, most arb value first</caption>
        <thead>
          <tr>
            <th className="l" scope="col">
              Region
            </th>
            <th className="split" aria-hidden="true" />
            <th scope="col">
              Share of
              <br />
              slots
            </th>
            <th scope="col">
              Share of
              <br />
              arb value
            </th>
            <th className="wide" scope="col">
              Arb value
            </th>
            <th scope="col">
              Per 1,000
              <br />
              slots
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={`${r.region} ${r.place}`}>
              <th scope="row">
                {r.region}
                <small>
                  {r.place && `${r.place}, `}
                  {int(r.leaders)} leader{r.leaders === 1 ? "" : "s"}
                </small>
              </th>
              <td className="split">
                <Pair slots={r.slots / slots} value={r.share} max={max} />
              </td>
              <td title={`${int(r.slots)} leader slots`}>{pct(r.slots / slots)}</td>
              <td title={exact(r.value)}>{pct(r.share)}</td>
              <td className="wide">{exact(r.value)}</td>
              <td>{r.slots >= MIN_SLOTS ? exact(r.rate) : <span className="muted">Too few</span>}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

async function Validators({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const loaded = await loadValidators(w);
  const d = loaded.data;
  const W = d?.window ?? null;

  const views = () => {
    if (!d) return <NotConnected loaded={loaded} what="the figures per validator" />;
    // The API groups unrecorded and unregistered client ids as "Unknown", as on the scheduler page.
    const all = d.validators.map((v) => (v.client === "Unknown" ? { ...v, client: "Unidentified client" } : v));
    if (!all.length) return <p>No block was recorded in this window. A longer window may have some.</p>;
    const [slots, value] = [slotsOf(all), valueOf(all)];
    const rate = (value / slots) * 1000;
    const groups = bySlots(all);
    const top = groups[0];
    const gmax = Math.max(...groups.flatMap((g) => [g.slots, g.value]));
    const half = holdingHalf(all);
    const withArb = all.filter((v) => v.arb_count > 0).length;
    const enough = all.filter((v) => v.leader_slots >= MIN_SLOTS);
    const dots = enough.map((v): Dot => [v.name ?? shortKey(v.identity), v.leader_slots, v.arb_value_usd, v.arb_value_per_1k_slots_usd]);
    const rows = all.map(
      (v): Row => [v.identity, v.name, v.client, v.city, countryOf(v), v.stake_sol, v.leader_slots, v.arb_count, v.arb_value_usd, v.arb_value_share, v.arb_value_per_1k_slots_usd, v.backrun_value_usd, v.jito_tips_usd],
    );
    return (
      <>
        <KpiStrip
          items={[
            { label: "Block leaders", value: int(all.length), note: `${int(withArb)} with a long-tail arb in a block` },
            { label: "Arb value in their blocks", value: money(value), note: exact(value) },
            { label: "Per 1,000 leader slots", value: exact(rate), note: `over ${int(slots)} slots with a block` },
            { label: "Leaders holding half of it", value: int(half), note: `${pct(half / all.length)} of the leaders` },
            { label: `In the ${top.leaders} with most slots`, value: pct(top.value), note: `of arb value, on ${pct(top.slots)} of the slots` },
          ]}
        />
        <PanelGrid>
          <Panel span={5} title="Share of slots and of arb value" hint="Leaders ranked by how many slots they led, in four groups. With arb value spread evenly over slots, both bars would be as long.">
            {KEYS}
            <ul className="groups">
              {groups.map((g) => (
                <li key={g.label}>
                  <span>{g.label}</span>
                  <Pair slots={g.slots} value={g.value} max={gmax} />
                  <span className="figs">
                    <span>
                      <span className="sr-only">Slots </span>
                      {pct(g.slots)}
                    </span>
                    <b>
                      <span className="sr-only">Arb value </span>
                      {pct(g.value)}
                    </b>
                  </span>
                </li>
              ))}
            </ul>
          </Panel>
          <Panel span={7} title="Rate against leader slots" hint={`The ${int(enough.length)} leaders with at least ${MIN_SLOTS} leader slots in the window, one dot each. On fewer slots, a single large arb sets the rate.`}>
            {dots.length ? <RateChart dots={dots} rate={rate} /> : <p className="say">No leader had {MIN_SLOTS} slots in this window. A longer window may have some.</p>}
          </Panel>
          <Panel title="By region" hint={`Where the leader’s public network address is, by IP geolocation. A hub such as FRA takes in the towns within 55 km of it. A rate needs at least ${MIN_SLOTS} leader slots.`}>
            <Regions vs={all} slots={slots} />
          </Panel>
          <Panel
            title="Every block leader"
            hint={`Arb value is what arbs made from the pools in the blocks a validator led, before costs: it went to searchers, not to the validator. Leaders under ${MIN_SLOTS} slots have no ranked rate. Validators choose their own names.`}
          >
            <ValidatorTable rows={rows} file={`atlas-validators-${w}.csv`} />
          </Panel>
        </PanelGrid>
      </>
    );
  };

  return (
    <div className="pg-validators">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Arb value by validator" window={w}>
            <Period
              w={w}
              window={W}
              line={W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC, ${span(W.covered_seconds)} covered` : SPAN[w]}
              live={d ? `${WNAME[w]} window: ${int(d.validators.length)} block leaders` : `${WNAME[w]} window`}
            />
            <p>
              The long-tail arbs in each validator&rsquo;s blocks. Arb value is what the arbs made from the pools, not money a validator took.{" "}
              <Link className="link" href="/methodology">
                How arb value is measured
              </Link>
            </p>
          </PageHead>
          {views()}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Arb value, leader slots, client, place and stake: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}), long-tail tokens only. Names: published on chain by each validator. Place and stake are the newest recorded.`
            : "Arb value, leader slots, client, place and stake: our data. Names: published on chain by each validator."
        }
      />
    </div>
  );
}

export default function ValidatorsPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Validators searchParams={searchParams} />
    </Suspense>
  );
}
