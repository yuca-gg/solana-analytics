import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { type ReactNode, Suspense } from "react";
import { isArb } from "@/base58";
import { CopyButton } from "@/components/CopyButton";
import { KpiStrip } from "@/components/KpiStrip";
import { Logo } from "@/components/Logo";
import { PageHead } from "@/components/PageHead";
import { Panel, PanelGrid } from "@/components/Panel";
import { SiteFooter } from "@/components/SiteFooter";
import { dateTimeSec, dexName, exact, int, pct2, shortKey, units } from "@/format";
import { PROFIT_MINTS } from "@/lib/atlas";
import { loadArbDetail, loadIdentities, loadPools, loadValidators, tokenPages } from "@/lib/data";
import { parseWindow, windowQuery } from "@/lib/windows";
import { NotConnected } from "../../../_shell/NotConnected";
import { cgCredit } from "../../../_shell/ranking";
import { paid } from "../../../arbs/calc";
import { poolUrl } from "../../../markets/PoolMap";
import { isLoop, left } from "./path";
import "./page.css";

export const metadata: Metadata = { title: "One arb" };

type Params = Promise<{ slot: string; signature: string }>;
type SearchParams = Promise<Record<string, string | string[] | undefined>>;

/// How a trade reached its DEXes, where the API does not name a router.
const THROUGH: Record<string, string> = { direct: "No router, the DEXes directly", unlisted: "A program we do not list" };

const solscan = (kind: "tx" | "account" | "block", id: string | number) => `https://solscan.io/${kind}/${id}`;

/// An address or a signature: its short form, a link to it on Solscan and a copy button.
const Key = ({ kind = "account", id, what }: { kind?: "tx" | "account"; id: string; what: string }) => (
  <span className="key">
    <a className="link mono" href={solscan(kind, id)} rel="noopener" title={id} aria-label={`${what} ${shortKey(id)} on Solscan`}>
      {shortKey(id)}
    </a>
    <CopyButton text={id} what={what.toLowerCase()} />
  </span>
);

const Facts = ({ rows }: { rows: [string, ReactNode][] }) => (
  <dl className="facts">
    {rows.map(([k, v]) => (
      <div key={k}>
        <dt>{k}</dt>
        <dd>{v}</dd>
      </div>
    ))}
  </dl>
);

async function ArbBody({ params, searchParams }: { params: Params; searchParams: SearchParams }) {
  const { slot, signature } = await params;
  if (!isArb(slot, signature)) notFound();
  const loaded = await loadArbDetail(slot, signature);
  const a = loaded.data?.arb;

  if (!a)
    return (
      <div className="pg-arb">
        <main id="main" tabIndex={-1}>
          <div className="wrap">
            <PageHead title="One arb">
              <p>
                Transaction <Key kind="tx" id={signature} what="Transaction" /> in slot {int(Number(slot))}
              </p>
            </PageHead>
            <NotConnected loaded={loaded} what="this arb" />
          </div>
        </main>
        <SiteFooter sources="Arbs: our data." />
      </div>
    );

  // The list that led here names its window; without one, the longest is the likeliest to hold the leader.
  const { window } = await searchParams;
  const w = window ? parseWindow(window) : "30d";
  const wq = windowQuery(w);
  const { swaps, route } = a;
  const mints = [...new Set([a.mint, a.profit_mint, ...swaps.flatMap((s) => [s.mint_in, s.mint_out])])];
  const addresses = [...swaps, ...route].flatMap((s) => (s.pool ? [s.pool] : []));
  const [ids, pools, pages, validators] = await Promise.all([loadIdentities(mints), loadPools(addresses), tokenPages(), loadValidators(w)]);

  const symbol = (m: string) => PROFIT_MINTS[m]?.[0] ?? (ids.byMint.get(m)?.symbol || shortKey(m));
  const amount = (m: string, atomic: string) => {
    const decimals = PROFIT_MINTS[m]?.[1] ?? ids.byMint.get(m)?.decimals;
    return decimals == null ? `${units(atomic, 0)} atomic units of ${symbol(m)}` : `${units(atomic, decimals)} ${symbol(m)}`;
  };
  const token = (m: string) => <Logo image={ids.byMint.get(m)?.image ?? null} symbol={symbol(m)} mint={m} band={-1} />;
  const Side = ({ what, m, atomic }: { what: string; m: string; atomic: string }) => (
    <div className="side-of">
      {token(m)}
      <p title={m}>
        <span>{what}</span> {amount(m, atomic)}
      </p>
    </div>
  );
  const place = (dex: string, pool: string | null) => (
    <div className="at">
      <b>{dexName(dex)}</b>
      {pool ? (
        <a className="link" href={poolUrl(pool)} rel="noopener" title={pool} aria-label={`Pool ${pools.get(pool)?.name ?? ""} ${shortKey(pool)} on GeckoTerminal`}>
          {pools.get(pool)?.name} <span className="mono">{shortKey(pool)}</span>
        </a>
      ) : (
        <span className="muted">Pool not recorded</span>
      )}
    </div>
  );

  const name = ids.byMint.get(a.mint)?.name ?? shortKey(a.mint);
  const start = swaps[0]?.mint_in;
  const nets = left(swaps);
  const bill = [
    ["Base fee", a.base_fee_lamports, a.base_fee_usd],
    ["Priority fee", a.priority_fee_lamports, a.priority_fee_usd],
    ["Jito tip", a.jito_tip_lamports, a.jito_tip_usd],
  ] as const;
  const cost = a.cost_usd;
  const net = a.profit_usd - cost;
  const part = (cost / a.profit_usd) * 100;
  const whole = swaps.length === a.legs;
  const signed = (v: number) => (v < 0 ? `−${exact(-v)}` : exact(v));
  const dexes = new Set(route.map((h) => h.dex)).size;
  const leader = validators.data?.validators.find((v) => v.identity === a.leader)?.name;
  const t = a.trigger;

  return (
    <div className="pg-arb">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title={`${a.profit_usd < 0.01 ? "Under $0.01" : exact(a.profit_usd)} arb on ${name}`}>
            <p>
              <time dateTime={a.time}>{dateTimeSec(a.time)}</time> UTC, slot {int(a.slot)}.{" "}
              <a className="link" href={solscan("tx", a.signature)} rel="noopener">
                See the transaction on Solscan
              </a>
            </p>
            <p>
              An arb buys a token in one pool and sells it in another at a better price, all in one transaction, and keeps the difference.{" "}
              <Link className="link" href="/methodology">
                How arbs are found
              </Link>
            </p>
          </PageHead>

          <KpiStrip
            items={[
              { label: "Profit before costs", value: a.profit_usd < 0.01 ? "<$0.01" : exact(a.profit_usd), note: amount(a.profit_mint, a.profit_atomic) },
              { label: "Recorded costs", value: cost < 0.01 ? "<$0.01" : exact(cost), note: a.profit_usd > 0 ? `${part < 0.005 ? "<0.01%" : pct2(part)} of the profit` : undefined },
              { label: "Left after them", value: signed(net), note: "tips to accounts other than Jito’s are not recorded" },
              { label: "Swaps", value: int(a.legs), note: route.length < a.legs ? `${route.length} with a known DEX` : `on ${dexes} DEX${dexes === 1 ? "" : "es"}` },
              a.trigger_distance != null
                ? { label: "Transactions after its trade", value: int(a.trigger_distance), note: a.trigger_distance === 1 ? "the next non-vote transaction" : "non-vote ones" }
                : { label: "Trade it followed", value: "None", note: "not a back-run of an identified trade" },
            ]}
          />

          <PanelGrid>
            <Panel
              title="Swap by swap"
              hint={
                swaps.length
                  ? whole && isLoop(swaps)
                    ? `In the order they ran: the path starts with ${symbol(start)} and comes back to it.`
                    : "In the order they ran."
                  : "The amounts of this arb’s swaps were not all recorded. These are the DEXes and pools it went through, in order."
              }
            >
              <ol className={`path${swaps.length ? "" : " bare"}`}>
                {swaps.length
                  ? swaps.map((s, i) => (
                      <li key={i}>
                        <Side what="Gave" m={s.mint_in} atomic={s.amount_in} />
                        {place(s.dex, s.pool)}
                        <Side what="Got" m={s.mint_out} atomic={s.amount_out} />
                      </li>
                    ))
                  : route.map((h, i) => <li key={i}>{place(h.dex, h.pool)}</li>)}
              </ol>
              {whole && (
                <div className="sum">
                  <h3>What the swaps left</h3>
                  <ul>
                    {nets.map(([m, v]) => (
                      <li key={m}>
                        {token(m)}
                        <b>
                          {v < BigInt(0) ? "−" : "+"}
                          {amount(m, String(v < BigInt(0) ? -v : v))}
                        </b>
                      </li>
                    ))}
                  </ul>
                  {String(nets.find(([m]) => m === a.profit_mint)?.[1]) !== a.profit_atomic && (
                    <p className="say">
                      The recorded profit, {amount(a.profit_mint, a.profit_atomic)}, is what the account that paid the fees gained. It differs from what the swaps left, and our data
                      does not say where the difference went.
                    </p>
                  )}
                </div>
              )}
              {(swaps.length || route.length) < a.legs && (
                <p className="say">
                  {swaps.length || route.length} of its {a.legs} swaps were decoded, so the path has a gap.
                </p>
              )}
            </Panel>

            <Panel span={4} title="What it paid" hint={`In dollars at the slot’s SOL price, ${exact(a.sol_price_usd)}.`}>
              <table className="tbl bill">
                <tbody>
                  <tr>
                    <th scope="row">Profit before costs</th>
                    <td>{a.profit_usd < 0.01 ? "<$0.01" : exact(a.profit_usd)}</td>
                  </tr>
                  {bill.map(([k, v, usd]) => (
                    <tr key={k}>
                      <th scope="row">
                        {k}
                        {v !== "0" && <small>{units(v, 9)} SOL</small>}
                      </th>
                      <td>{v === "0" ? "None recorded" : paid(usd)}</td>
                    </tr>
                  ))}
                </tbody>
                <tfoot>
                  <tr>
                    <th scope="row">Left after recorded costs</th>
                    <td>{signed(net)}</td>
                  </tr>
                </tfoot>
              </table>
              <p className="panel-foot">Only tips to Jito are recorded. A tip sent to another account would lower what was left.</p>
            </Panel>

            <Panel span={4} title={a.trigger_signature ? "The trade it followed" : "No identified trade before it"} hint={a.trigger_signature ? "An identified trade just before the arb, in the same batch of block data." : undefined}>
              {a.trigger_signature ? (
                <Facts
                  rows={[
                    ["App", a.app ?? "Not identified"],
                    ...(a.trigger_route ? ([["Sent through", THROUGH[a.trigger_route] ?? a.trigger_route]] as [string, ReactNode][]) : []),
                    ...(t ? ([["Trade", `${t.side === "buy" ? `Bought ${symbol(a.mint)}` : t.side === "sell" ? `Sold ${symbol(a.mint)}` : `Traded ${symbol(a.mint)}`}${t.value_usd == null ? "" : `, ${exact(t.value_usd)}`}`]] as [string, ReactNode][]) : []),
                    ...(t?.dexes.length ? ([["On", t.dexes.map(dexName).join(", ")]] as [string, ReactNode][]) : []),
                    ["Distance", a.trigger_distance === 1 ? "The arb was the next non-vote transaction" : `${int(a.trigger_distance!)} non-vote transactions`],
                    ["Transaction", <Key key="t" kind="tx" id={a.trigger_signature} what="Trade" />],
                  ]}
                />
              ) : (
                <p className="say">Our data has no identified trade just before this arb in the same batch of block data, so it does not count as a back-run.</p>
              )}
            </Panel>

            <Panel span={4} className="who" title="Who sent it and where it landed" hint="The searcher is the account that paid the fees. The Atlas does not say who runs an address.">
              <Facts
                rows={[
                  ["Searcher", <Key key="s" id={a.searcher} what="Searcher" />],
                  ["Program", a.program ? <Key key="p" id={a.program} what="Program" /> : "None of its own"],
                  [
                    "Block leader",
                    <span key="l" className="leader">
                      <Link className="link" href={`/validators?window=${w}&q=${a.leader}`}>
                        {leader ?? "Unnamed validator"}
                      </Link>
                      <Key id={a.leader} what="Block leader" />
                    </span>,
                  ],
                  ["Leader’s client", a.client === "Unknown" ? "Unidentified client" : a.client],
                  [
                    "Slot",
                    <a key="b" className="link" href={solscan("block", a.slot)} rel="noopener">
                      {int(a.slot)}
                    </a>,
                  ],
                  ["Transaction", <Key key="t" kind="tx" id={a.signature} what="Transaction" />],
                ]}
              />
            </Panel>
          </PanelGrid>
          <p className="onward">
            {(!pages || pages.includes(a.mint)) && (
              <Link className="more" href={`/token/${a.mint}${wq}`}>
                All figures for {name}
              </Link>
            )}
            <Link className="more" href={`/arbs${wq}`}>
              The largest arbs
            </Link>
          </p>
        </div>
      </main>
      <SiteFooter sources={`Arb, costs, trade and block leader: our data. Token names, logos and decimals, and pool names: ${cgCredit(ids)}.`} />
    </div>
  );
}

export default function ArbPage(props: { params: Params; searchParams: SearchParams }) {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <ArbBody {...props} />
    </Suspense>
  );
}
