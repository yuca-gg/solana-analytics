import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { Period } from "@/components/Controls";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dayTime, exact, int, pct2, span } from "@/format";
import { loadSchedulers } from "@/lib/data";
import { SPAN, WNAME, parseWindow } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { type Row, SchedulerChart } from "./SchedulerChart";
import "./page.css";

export const metadata: Metadata = { title: "Arb value by block scheduler" };

type SearchParams = Promise<Record<string, string | string[] | undefined>>;

/// Under this share of the window's leader slots a client's rate rests on too few blocks to chart.
const MIN_SHARE = 1;
/// The API groups unrecorded and unregistered client ids as "Unknown"; the page names what that group is.
const NAMES: Record<string, string> = { Unknown: "Unidentified client" };

async function Schedulers({ searchParams }: { searchParams: SearchParams }) {
  const w = parseWindow((await searchParams).window);
  const loaded = await loadSchedulers(w);
  const d = loaded.data;
  const W = d?.window ?? null;
  const all = (d?.schedulers ?? []).map((r) => ({ ...r, client: NAMES[r.client] ?? r.client })).sort((a, b) => b.leader_slot_share - a.leader_slot_share);
  const rows = all.filter((r) => r.leader_slot_share >= MIN_SHARE);
  const thin = all.filter((r) => r.leader_slot_share < MIN_SHARE);
  const slots = all.reduce((s, r) => s + r.leader_slots, 0);
  const arb = all.reduce((s, r) => s + r.arb_value_usd, 0);
  // The reference rate stays over every client, charted or not.
  const rate = slots > 0 ? (arb / slots) * 1000 : 0;
  const line = (r: (typeof all)[number], cls: string) => (
    <tr key={r.client}>
      <td>{r.client}</td>
      <td data-label="Slots">{int(r.leader_slots)}</td>
      <td data-label="Share" className="pct">
        {pct2(r.leader_slot_share)}
      </td>
      <td data-label="Arb value">{exact(r.arb_value_usd)}</td>
      <td data-label="Share" className="pct">
        {pct2(r.arb_value_share)}
      </td>
      <td data-label="Per 1,000 slots" className={cls}>
        {exact(r.usd_per_1000_leader_slots)}
      </td>
    </tr>
  );

  return (
    <div className="pg-schedulers">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Arb value by block scheduler" window={w}>
            <Period w={w} window={W} line={W ? `${SPAN[w]} to ${dayTime(W.end_time)} UTC, ${span(W.covered_seconds)} covered` : SPAN[w]} live={`${WNAME[w]} window: ${all.length} clients`} />
            <p>
              USD per 1,000 leader slots: the long-tail arb value in the blocks a client produced, divided by the slots it led, times 1,000, so a client does not rank
              higher only for leading more slots.{" "}
              <Link className="link" href="/methodology">
                How arb value is measured
              </Link>
            </p>
          </PageHead>

          {!d || !W ? (
            <NotConnected loaded={loaded} what="the scheduler breakdown" />
          ) : (
            <PanelGrid>
              <Panel title="Rate per 1,000 leader slots, and share" hint="Clients with at least 1% of the window&rsquo;s leader slots, largest first. The line marks the rate across all clients.">
                  <SchedulerChart rows={rows.map((r): Row => [r.client, r.leader_slots, r.leader_slot_share, r.arb_value_usd, r.arb_value_share, r.usd_per_1000_leader_slots])} rate={rate} />
                  <div className="panel-foot">
                    <p>Hover or tap a client for its figures. The table below lists every value.</p>
                    <p>
                      {rows.length} of {all.length} clients charted; reference over all {int(slots)} leader slots and {exact(arb)} arb value
                    </p>
                  </div>
              </Panel>

              <Panel title="Every client">
                <table className="sched" id="sched">
                  <caption className="sr-only" id="sched-cap">
                    Long-tail arb value by block scheduler client, {SPAN[w]} to {dayTime(W.end_time)} UTC, sorted by share of leader slots; clients under {MIN_SHARE}% of the
                    slots listed last
                  </caption>
                  <thead>
                    <tr>
                      <th scope="col">Client</th>
                      <th scope="col">Leader slots</th>
                      <th scope="col">Share of slots</th>
                      <th scope="col">Arb value</th>
                      <th scope="col">Share of arb value</th>
                      <th scope="col">USD per 1,000 leader slots</th>
                    </tr>
                  </thead>
                  <tbody>{rows.map((r) => line(r, "key-fig"))}</tbody>
                  {thin.length > 0 && (
                    <tbody className="thin">
                      <tr className="group">
                        <th scope="rowgroup" colSpan={6}>
                          Too few leader slots for a stable rate: under {MIN_SHARE}% of the window, not charted
                        </th>
                      </tr>
                      {thin.map((r) => line(r, "thin-fig"))}
                    </tbody>
                  )}
                  <tfoot>
                    <tr>
                      <td>All clients</td>
                      <td data-label="Slots">{int(slots)}</td>
                      <td data-label="Share" className="pct">
                        100%
                      </td>
                      <td data-label="Arb value">{exact(arb)}</td>
                      <td data-label="Share" className="pct">
                        100%
                      </td>
                      <td data-label="Per 1,000 slots" className="key-fig">
                        {exact(rate)}
                      </td>
                    </tr>
                  </tfoot>
                </table>
                <p className="notes">
                  Each block counts toward the client our data has for its leader. &ldquo;Unidentified client&rdquo; groups leaders whose client id is not in our client
                  registry, or that reported none. Clients with under 1% of the window&rsquo;s leader slots are listed but not charted. Arb value counts only arbs
                  attributed to a long-tail token.
                </p>
              </Panel>
            </PanelGrid>
          )}
        </div>
      </main>
      <SiteFooter
        sources={
          W
            ? `Arb value and leader slots: our data, ${WNAME[w]} window from ${dayTime(W.start_time)} to ${dayTime(W.end_time)} UTC (slots ${int(W.first_slot)} to ${int(W.last_slot)}). Scheduler client: the one our data has for each block’s leader.`
            : "Arb value and leader slots: our data."
        }
      />
    </div>
  );
}

export default function SchedulersPage({ searchParams }: { searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Schedulers searchParams={searchParams} />
    </Suspense>
  );
}
