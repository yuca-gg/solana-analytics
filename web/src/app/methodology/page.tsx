import type { Metadata } from "next";
import Link from "next/link";
import { type ReactNode, Suspense } from "react";
import { Logo } from "@/components/Logo";
import { PageHead } from "@/components/PageHead";
import { Plate } from "@/components/Plate";
import { SiteFooter } from "@/components/SiteFooter";
import { date, dateTimeSec, exact, fmt, hms, int, pct2, span, units } from "@/format";
import { PROFIT_MINTS, bandOf, rowsOf } from "@/lib/atlas";
import { CANDLES } from "@/lib/candles";
import { loadIdentities, loadMeta, loadRanking, loadSchedulers, loadTokenArbs, loadTokenSeries, tokenPages } from "@/lib/data";
import { dataSource } from "@/lib/dataSource";
import { WINDOWS } from "@/lib/windows";
import { NotConnected } from "../_shell/NotConnected";
import { MIN_SLOTS } from "../validators/calc";
import { Toc } from "./Toc";
import "./page.css";

export const metadata: Metadata = { title: "Methodology" };

/// The worked example's token. Every figure about it is read from the data; when this edition does
/// not rank it in the 24-hour window, the example falls back to the window's leakage leader.
const EXAMPLE = "CiYjMv6g6QvsAExDtdpcHPraCcZPRNu28Fad4ekEETCH";

const n2 = (v: number) => fmt({ minimumFractionDigits: 2, maximumFractionDigits: 2 }, v);
/// A ratio cut to four decimals, marked as cut: "17.9685…".
const cut4 = (v: number) => `${fmt({ minimumFractionDigits: 4, maximumFractionDigits: 4, roundingMode: "trunc" }, v)}…`;

function Fig({ labelledby, children }: { labelledby: string; children: ReactNode }) {
  return (
    <Plate as="figure" aria-labelledby={labelledby}>
      {children}
    </Plate>
  );
}

async function Methodology() {
  const [meta, r24, sch24, sch1h, sch30, pages] = await Promise.all([loadMeta(), loadRanking("24h"), loadSchedulers("24h"), loadSchedulers("1h"), loadSchedulers("30d"), tokenPages()]);
  const M = meta.data;
  const rows = r24.data ? rowsOf(r24.data) : [];
  const W24 = r24.data?.[0]?.window ?? null;
  const ex =
    rows.find((r) => r.mint === EXAMPLE) ??
    rows.filter((r) => r.arb_value_usd > 0 && r.volume_usd > 0).sort((x, y) => y.arb_value_usd / y.volume_usd - x.arb_value_usd / x.volume_usd)[0] ??
    null;
  const [ids, series, arbs] = ex ? await Promise.all([loadIdentities([ex.mint]), loadTokenSeries(ex.mint, "24h"), loadTokenArbs(ex.mint)]) : [null, null, null];
  const cg = ex && ids?.byMint.get(ex.mint);
  const exName = cg?.name ?? (ex ? `${ex.mint.slice(0, 4)}…${ex.mint.slice(-4)}` : "");
  const exHref = ex && (!pages || pages.includes(ex.mint)) ? `/token/${ex.mint}` : null;
  const asOf = M?.as_of.time ?? W24?.end_time ?? null;
  const cgDate = ids?.fetchedAt ? date(ids.fetchedAt) : null;
  const bs = M?.bucket_slots ?? series?.data?.bucket_slots ?? 9000;

  // Bucket gaps in the 24-hour window, from the example's series (one point per bucket, no gaps).
  const pts = series?.data?.points ?? [];
  const starts = pts.map((p) => Date.parse(p.bucket_start_time) / 1000);
  const gaps = starts.slice(1).map((t, i) => t - starts[i]);
  const avgGap = gaps.length ? gaps.reduce((s, g) => s + g, 0) / gaps.length : 0;

  // How the 1-hour window resolved: the bucket just before it, read from the same series.
  const W1 = sch1h.data?.window ?? null;
  const outPt = W1 && pts.find((p) => p.bucket_start_slot === W1.first_slot - bs);
  const tl =
    W1 && outPt
      ? (() => {
          const tOut = Date.parse(outPt.bucket_start_time);
          const tIn = Date.parse(W1.start_time);
          const end = Date.parse(W1.end_time);
          const cutT = end - 3600e3;
          const at = (t: number) => `${(((t - tOut) / (end - tOut)) * 100).toFixed(2)}%`;
          const first = W1.first_slot / bs;
          const last = Math.floor(W1.last_slot / bs);
          return { tOut, tIn, end, cutT, cutAt: at(cutT), inAt: at(tIn), out: first - 1, first, last };
        })()
      : null;

  const S = sch24.data;
  const big = S && [...S.schedulers].sort((a, b) => b.leader_slots - a.leader_slots)[0];
  const unknown = S?.schedulers.find((r) => r.client === "Unknown");
  const W30 = sch30.data?.window ?? null;

  const zero = arbs?.data?.arbs.find((a) => a.profit_usd === 0 && PROFIT_MINTS[a.profit_mint]);
  const zp = zero && PROFIT_MINTS[zero.profit_mint];
  const snapshot = dataSource() === "snapshot";
  const exRate = ex && ex.leakage_rate != null ? ex.leakage_rate : null;

  return (
    <div className="pg-methodology">
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Methodology">
            <p>What every figure on the Atlas measures, how it is computed and where it comes from. Field names in mono are the names in the Atlas API.</p>
            {M ? (
              <ul className="edition">
                <li>
                  Our data up to{" "}
                  <b>
                    <time dateTime={M.as_of.time}>{dateTimeSec(M.as_of.time)} UTC</time>
                  </b>
                  , slot <b>{int(M.as_of.slot)}</b>
                </li>
                {cgDate && ids?.fetchedAt && (
                  <li>
                    CoinGecko data from{" "}
                    <b>
                      <time dateTime={ids.fetchedAt.slice(0, 10)}>{cgDate}</time>
                    </b>
                  </li>
                )}
              </ul>
            ) : (
              <NotConnected loaded={meta} what="the edition’s metadata" />
            )}
          </PageHead>

          <div className="doc">
            <Toc />

            <article>
              <section id="long-tail" aria-labelledby="long-tail-h">
                <h2 id="long-tail-h">Long-tail tokens</h2>
                <p>
                  A long-tail token is any Solana token outside the majors: not SOL, not a stablecoin, not a wrapped or bridged asset from another chain (such as cbBTC,
                  WBTC or WETH), not a liquid staking token, not a token backed by another crypto asset, not a tokenized stock or fund, and not in CoinGecko&rsquo;s top{" "}
                  {int(M?.long_tail.top_market_cap ?? 200)} coins by market cap. The classification uses CoinGecko data: its category lists, refreshed daily, the chain
                  it gives as a coin&rsquo;s home, and its market cap ranking.
                </p>
                <p>
                  CoinGecko&rsquo;s default ranking leaves out coins backed by other coins it already counts, such as JLP, the Jupiter Perps liquidity token. CoinGecko
                  also has a ranking that includes them, and a coin in the top {int(M?.long_tail.top_market_cap ?? 200)} of either one is not long tail.
                </p>
                <p>
                  A coin that exists on several chains counts as bridged when CoinGecko gives another chain, or none, as its home. A token CoinGecko has no coin for is
                  long tail, with 24 exceptions listed by address in our code: 21 tokenized stocks and funds that carry Backpack Securities&rsquo; on-chain authority, and
                  three wrapped coins (NEAR, Monero and Cardano). A dollar token or a bridged asset that neither CoinGecko nor this list has can still appear.
                </p>
                <p>
                  Token names are not unique. When CoinGecko lists no coin for a mint but lists a coin with the same name and symbol, the mint is marked{" "}
                  <strong>Name is on CoinGecko, mint is not</strong>, followed by the number of wallets that hold this mint when CoinGecko counts them. The
                  marker is not a verdict: some marked tokens may be genuine versions that CoinGecko has not linked to the mint. They stay on the map and in the full list
                  and count like any long-tail token. The top tens and the map&rsquo;s labels name only tokens CoinGecko has a coin for.
                </p>
                <h3>Token types</h3>
                <p>
                  Each long-tail token has one type (<code>token_type</code>), from CoinGecko&rsquo;s category lists. A coin in several takes the first that fits, in this
                  order: memecoin, real-world asset, AI, DePIN, gaming and NFT, DeFi. A token in none of them is a launchpad token when CoinGecko has launchpad data for
                  it, as for a token created on Pump.fun, and other when it doesn&rsquo;t.
                </p>
                <p>
                  CoinGecko gives categories only to coins it lists, so most memes are not under memecoin: they are launchpad tokens that nobody has categorized. A type
                  describes the token, not the arbs in it.
                </p>
                <h3>Volume floor</h3>
                <p>
                  The ranking lists a long-tail token only when its non-wash volume in the window reaches the window&rsquo;s floor, so the leakage of a token with a
                  handful of trades cannot dominate it. The floor is $10,000 per 24 hours, prorated to the window length and rounded to whole dollars.
                </p>
                {M && (
                  <table className="ref">
                    <caption>
                      Volume floor per window (<code>volume_floor_usd</code>)
                    </caption>
                    <thead>
                      <tr>
                        <th scope="col">Window</th>
                        <th scope="col" className="r">
                          Nominal length
                        </th>
                        <th scope="col" className="r">
                          Non-wash volume floor
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {M.windows.map((w) => (
                        <tr key={w.window}>
                          <td>{w.window}</td>
                          <td className="r">{int(w.seconds)} s</td>
                          <td className="r">${int(w.volume_floor_usd)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
                <p>
                  A token below the floor is left out of the ranking, and the API still serves its figures with <code>passes_volume_floor: false</code>. The base mints
                  (SOL, USDC, USDT, USD1, USDS) are never listed.
                </p>
              </section>

              <section id="leakage" aria-labelledby="leakage-h">
                <h2 id="leakage-h">Leakage and arbs</h2>
                <p>
                  Leakage is the Atlas&rsquo;s main measure: the dollars arbitrageurs took from a token for every $1,000 of its non-wash volume in the window. Dividing by
                  the token&rsquo;s own volume puts a small token and a large one on the same scale.
                </p>
                <Fig labelledby="formula-cap">
                  <p className="formula" role="math" aria-label="Leakage equals arb value divided by non-wash volume, times 1,000">
                    <span className="term">
                      <b>Leakage</b>
                      <span>USD per $1,000 traded</span>
                      <code>leakage_rate</code>
                    </span>
                    <span className="op" aria-hidden="true">
                      =
                    </span>
                    <span className="term">
                      <b>Arb value</b>
                      <span>USD, gross</span>
                      <code>arb_value_usd</code>
                    </span>
                    <span className="op" aria-hidden="true">
                      ÷
                    </span>
                    <span className="term">
                      <b>Non-wash volume</b>
                      <span>USD</span>
                      <code>volume_usd</code>
                    </span>
                    <span className="op" aria-hidden="true">
                      × 1,000
                    </span>
                  </p>
                  <figcaption id="formula-cap">
                    The API computes the rate from unrounded sums and rounds it to 2 decimal places. A token with no non-wash volume in the window has no rate (
                    <code>null</code>); such a token never reaches the ranking.
                  </figcaption>
                </Fig>

                <h3>What counts as an arb</h3>
                <p>
                  An arb is one atomic arbitrage transaction: across at least two decoded DEX swap legs on distinct pools, its fee payer ends up ahead in exactly one base
                  mint and unchanged on every other mint. The fee payer is read as the searcher. Every confirmed transaction is classified this way, block by
                  block, for the whole chain.
                </p>
                <dl className="defs">
                  <div>
                    <dt>Base mints</dt>
                    <dd>SOL (wSOL), USDC, USDT, USD1 and USDS. An arb&rsquo;s profit is always in one of them. USDC, USDT, USD1 and USDS are the stablecoins.</dd>
                  </div>
                  <div>
                    <dt>The token an arb counts toward</dt>
                    <dd>
                      The non-base mint with the largest gross flow in the arb: the sum of the absolute token-balance changes across all owners. Ties go to the greater
                      mint in base58 order. Every arb counts toward exactly one token. Arbs that only cycle base mints have no token and are left out of every figure.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Profit{" "}
                      <span className="f">
                        <code>profit_atomic</code>, <code>profit_usd</code>
                      </span>
                    </dt>
                    <dd>The fee payer&rsquo;s net gain in the profit mint. It is gross: transaction fees and tips are not subtracted.</dd>
                    <dd>It can differ from what the arb&rsquo;s swaps left, when the transaction also moved tokens in other ways. An arb&rsquo;s own page shows both.</dd>
                  </div>
                  <div>
                    <dt>
                      Recorded fees and Jito tips{" "}
                      <span className="f">
                        <code>cost_usd</code>
                      </span>
                    </dt>
                    <dd>
                      The network fees (base and priority) and the Jito tip an arb&rsquo;s transaction paid, at the block&rsquo;s SOL/USD price. Tips to other accounts are not seen, so
                      the real cost can be higher.
                    </dd>
                    <dd>
                      An arb counts as tipped when a Jito tip was recorded in its own transaction. &ldquo;No recorded Jito tip&rdquo; does not mean the searcher paid nothing
                      else to land: a tip to another service, or one sent in a separate transaction, is not seen.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Arb value{" "}
                      <span className="f">
                        <code>arb_value_usd</code>
                      </span>
                    </dt>
                    <dd>
                      The sum of the USD profit of every arb counted toward the token in the window. SOL profit converts at the SOL/USD price stamped on
                      the arb when it was recorded, so the figure does not move with today&rsquo;s SOL price; an arb without a stamp adds $0. Stablecoin profit counts at $1
                      per unit.
                    </dd>
                    <dd>
                      Split by profit mint in <code>arb_value_usd_by_profit_mint</code> (<code>sol</code>, <code>stablecoin</code>).
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Arbs{" "}
                      <span className="f">
                        <code>arb_count</code>
                      </span>
                    </dt>
                    <dd>
                      The number of arbs counted toward the token in the window. Split by route length, the number of decoded swap legs, in <code>arb_count_by_legs</code>{" "}
                      (2, 3, 4 or more).
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Searchers{" "}
                      <span className="f">
                        <code>unique_searchers</code>
                      </span>
                    </dt>
                    <dd>
                      Distinct fee payers across those arbs. The Searchers page lists them by address. One operator can run several, and the Atlas does not say who runs an
                      address.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Program{" "}
                      <span className="f">
                        <code>program</code>
                      </span>
                    </dt>
                    <dd>
                      The on-chain program the arb&rsquo;s transaction called to make its swaps, when it is neither a DEX nor a public router. Arbs with none are grouped in one
                      row: most of them called a public router such as Jupiter, or the DEXes directly.
                    </dd>
                  </div>
                </dl>

                <h3>Leakage classes on the map</h3>
                <p>The Atlas colors each token by its leakage class, in USD per $1,000. A class includes its lower bound.</p>
                <ul className="strata">
                  {["$10 and up", "$1 to $10", "$0.10 to $1", "$0.01 to $0.10", "Under $0.01", "No arb recorded"].map((label, i) => (
                    <li key={label}>
                      <i style={{ background: `var(--s${5 - i})` }} />
                      {label}
                    </li>
                  ))}
                </ul>
              </section>

              <section id="volume" aria-labelledby="volume-h">
                <h2 id="volume-h">Non-wash volume</h2>
                <p>
                  Volume is the denominator of leakage. It counts the base-mint side of the token&rsquo;s swaps and removes wash trading first, so a token whose volume
                  is inflated by round trips does not look safer than it is.
                </p>
                <dl className="defs">
                  <div>
                    <dt>Counted swap leg</dt>
                    <dd>A successful swap leg of the token with exactly one base-mint side and a base-side amount above 0. Only counted legs make volume.</dd>
                  </div>
                  <div>
                    <dt>
                      Wash volume{" "}
                      <span className="f">
                        <code>wash_volume_usd</code>
                      </span>
                    </dt>
                    <dd>
                      Counted legs that belong to a same-pool round trip: one transaction buys and sells the token on a single pool. Reported on its own and never added
                      to volume.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Non-wash volume{" "}
                      <span className="f">
                        <code>volume_usd</code>
                      </span>
                    </dt>
                    <dd>
                      The base-side USD value of every other counted leg in the window. SOL legs convert at the bucket&rsquo;s SOL/USD price, the mean of the price stamps
                      on the bucket&rsquo;s blocks (carried forward from the previous bucket when none of its blocks is stamped). Stablecoin legs count at $1 per unit.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Pools and DEXes{" "}
                      <span className="f">
                        <code>pool_count</code>, <code>dex_count</code>
                      </span>
                    </dt>
                    <dd>
                      Distinct pools with at least one counted leg of the token in the window, wash legs included, and the distinct DEX labels among them.
                    </dd>
                  </div>
                </dl>

                {ex && W24 && (
                  <>
                    <h3 id="example-h">Worked example</h3>
                    <p>One token in the 24-hour window, the site&rsquo;s default, computed from the figures the API published for it.</p>
                    <Fig labelledby="example-h">
                      <div className="ex-id">
                        <Logo image={cg?.image ?? null} symbol={cg?.symbol ?? null} mint={ex.mint} band={bandOf((ex.arb_value_usd / ex.volume_usd) * 1000)} size={36} />
                        <b>
                          {exHref ? (
                            <Link className="link" href={exHref}>
                              {exName}
                            </Link>
                          ) : (
                            exName
                          )}
                        </b>
                        <span>
                          {cg?.symbol ? `${cg.symbol} · ` : ""}
                          <span className="mono" title={ex.mint}>
                            {ex.mint.slice(0, 4)}…{ex.mint.slice(-4)}
                          </span>
                        </span>
                      </div>
                      <table className="ex">
                        <tbody>
                          <tr>
                            <th scope="row">Arb value</th>
                            <td>
                              <b>{exact(ex.arb_value_usd)}</b>
                              <small>
                                {int(ex.arb_count)} arbs by {int(ex.unique_searchers)} searchers; {exact(ex.arb_value_usd_by_profit_mint.sol)} taken in SOL,{" "}
                                {exact(ex.arb_value_usd_by_profit_mint.stablecoin)} in stablecoins
                              </small>
                            </td>
                          </tr>
                          <tr>
                            <th scope="row">Non-wash volume</th>
                            <td>
                              <b>{exact(ex.volume_usd)}</b>
                            </td>
                          </tr>
                          <tr>
                            <th scope="row">Wash volume</th>
                            <td>
                              <b>{exact(ex.wash_volume_usd)}</b>
                              <small>Excluded from the denominator</small>
                            </td>
                          </tr>
                          <tr className="result">
                            <th scope="row">Leakage</th>
                            <td>
                              <b>${n2(exRate ?? 0)}</b> per $1,000
                              <small className="calc">
                                {n2(ex.arb_value_usd)} ÷ {n2(ex.volume_usd)} × 1,000 = {cut4((ex.arb_value_usd / ex.volume_usd) * 1000)}, published as{" "}
                                <code>leakage_rate: {String(exRate)}</code>
                              </small>
                            </td>
                          </tr>
                          <tr>
                            <th scope="row">With wash counted</th>
                            <td>
                              <b>${n2((ex.arb_value_usd / (ex.volume_usd + ex.wash_volume_usd)) * 1000)}</b> per $1,000
                              <small className="calc">
                                {n2(ex.arb_value_usd)} ÷ {n2(ex.volume_usd + ex.wash_volume_usd)} × 1,000; shown for comparison, never used
                              </small>
                            </td>
                          </tr>
                        </tbody>
                      </table>
                      <figcaption>
                        24-hour window from {dateTimeSec(W24.start_time)} UTC to {dateTimeSec(W24.end_time)} UTC, slots {int(W24.first_slot)} to {int(W24.last_slot)}.
                      </figcaption>
                    </Fig>
                  </>
                )}
              </section>

              <section id="backruns" aria-labelledby="backruns-h">
                <h2 id="backruns-h">Back-runs, apps and pools</h2>
                <p>
                  The Arbs, How arbs land, Searchers, Apps and Pools &amp; DEXes pages count every arb whose token is long tail, with no volume floor, so their totals are
                  higher than the sum of the ranked tokens. They match the totals of the Schedulers and Validators pages.
                </p>
                <h3>Back-runs</h3>
                <p>
                  A back-run is an arb that landed right after someone else&rsquo;s trade moved a pool it uses. That trade is its trigger. The arb&rsquo;s profit is the
                  price gap the trade left between pools; it is not money taken out of the trade itself.
                </p>
                <dl className="defs">
                  <div>
                    <dt>
                      Trigger{" "}
                      <span className="f">
                        <code>trigger_signature</code>
                      </span>
                    </dt>
                    <dd>
                      The nearest earlier transaction of the same block that is not an arb, succeeded, came from another fee payer, traded at least one of the arb&rsquo;s pools, and was
                      sent by the leader in the same batch of block data. A trade that starts and ends in the same token is not a trigger, because it is probably an arb
                      too. Sharing only the token is not enough. An arb with no such transaction is counted as not a back-run.
                    </dd>
                    <dd>
                      The leader sends a batch as one unit, so an arb in its trigger&rsquo;s batch was placed there before the trade was public. An arb that reacted to a
                      trade from an earlier batch is not a back-run here. When one searcher lands several arbs on one trigger, only the first is a back-run.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Trigger distance{" "}
                      <span className="f">
                        <code>trigger_distance</code>
                      </span>
                    </dt>
                    <dd>
                      How many non-vote transactions after its trigger the arb landed: 1 is the very next one.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Back-run value{" "}
                      <span className="f">
                        <code>backrun_value_usd</code>
                      </span>
                    </dt>
                    <dd>
                      The sum of the profit of the back-runs, the same gross profit as arb value. The rest of arb value comes from arbs with no identified trigger.
                    </dd>
                  </div>
                </dl>
                <h3>Apps</h3>
                <p>
                  A trade belongs to the trading app whose fee wallet it paid. A trade that paid the fee wallets of two apps belongs to neither, and a trade that paid none is
                  in no app&rsquo;s figures. For such a trade the list of largest arbs says how it reached the DEXes (<code>trigger_route</code>): through a public router
                  such as Jupiter, directly, or through an unlisted program. An unlisted program can be an app, a router or a private bot: the Atlas does not guess which.
                </p>
                <dl className="defs">
                  <div>
                    <dt>
                      Volume of an app{" "}
                      <span className="f">
                        <code>volume_usd</code>, <code>volume_share</code>
                      </span>
                    </dt>
                    <dd>
                      The non-wash long-tail volume of the app&rsquo;s trades, and its share of the volume of all listed apps.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Back-run value of an app{" "}
                      <span className="f">
                        <code>backrun_value_usd</code>, <code>backrun_value_share</code>
                      </span>
                    </dt>
                    <dd>
                      The profit of the back-runs whose trigger is one of the app&rsquo;s trades, and its share of that value across all listed apps. Back-runs of trades from no listed app are
                      left out of the shares; <code>attributed_backrun_share</code> says how much of all back-run value the listed apps hold.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Rate of an app{" "}
                      <span className="f">
                        <code>leakage_rate</code>
                      </span>
                    </dt>
                    <dd>
                      The app&rsquo;s back-run value divided by its long-tail volume, times 1,000. It is not comparable with a token&rsquo;s leakage: a token&rsquo;s rate counts every arb, an
                      app&rsquo;s counts only back-runs. An app whose volume is under the window&rsquo;s floor gets no rate.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Top tokens of an app{" "}
                      <span className="f">
                        <code>top_tokens</code>
                      </span>
                    </dt>
                    <dd>
                      The tokens of the back-runs that followed the app&rsquo;s trades, by back-run value. A back-run shares a pool with its trigger, not always the token, so
                      its token can differ from the one the user traded.
                    </dd>
                  </div>
                </dl>
                <h3>Pools and DEX pairs</h3>
                <dl className="defs">
                  <div>
                    <dt>
                      Arb value of a pool{" "}
                      <span className="f">
                        <code>arb_value_usd</code>
                      </span>
                    </dt>
                    <dd>
                      Each arb&rsquo;s profit is split evenly over the distinct pools it used, however many trades it made in each. An arb&rsquo;s profit comes from the gap between pools, so no single pool
                      holds all of it. The parts of all pools add up to the window&rsquo;s arb value.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Buy and sell DEX{" "}
                      <span className="f">
                        <code>buy_dex</code>, <code>sell_dex</code>
                      </span>
                    </dt>
                    <dd>
                      The DEX where an arb bought the token and the DEX where it sold it. Only two-leg arbs whose two trades were both decoded are covered; longer routes have
                      no single pair.
                    </dd>
                  </div>
                </dl>
                <h3>Searchers</h3>
                <p>
                  The share of arb value that went to the top 1, 5, 10, 25, 50 and 100 searchers of the window (<code>searcher_concentration</code>), and the 25 largest
                  by address (<code>top_searchers</code>). A searcher is the account that paid the transaction&rsquo;s fee, which is public on chain. One operator with
                  several fee payers counts as several, so the real concentration can be higher. An address says who paid for the arbs, not who runs it.
                </p>
                <h3>The long tail&rsquo;s share of all arbs</h3>
                <p>
                  Every other figure in the Atlas counts arbs on long-tail tokens only. This one (<code>by_token_class</code>) counts every arb of the window and splits the
                  value by the class of its token, with the rule above. An arb between SOL and the base stablecoins alone has no such token and is its own class. The value
                  of all a searcher&rsquo;s arbs (<code>all_arb_value_usd</code>) is counted the same way.
                </p>
              </section>

              <section id="feed" aria-labelledby="feed-h">
                <h2 id="feed-h">The arb feed</h2>
                <p>
                  The feed on the home page lists long-tail arbs one by one, in the order they landed. It has no volume floor and ignores the window switch. Arbs with a
                  profit under $0.01 are left out, so the feed holds fewer arbs than the totals count. An arb whose token is not classified yet is left out until it is.
                </p>
                <dl className="defs">
                  <div>
                    <dt>
                      The trade before the arb{" "}
                      <span className="f">
                        <code>trigger</code>
                      </span>
                    </dt>
                    <dd>
                      A back-run is listed with its trigger: the app, when the trade paid a listed app&rsquo;s fee wallet, whether it bought or sold the arb&rsquo;s token, and
                      how many transactions later the arb landed. An arb listed without a trade is not a back-run.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Size of that trade{" "}
                      <span className="f">
                        <code>value_usd</code>
                      </span>
                    </dt>
                    <dd>
                      The SOL or stablecoin side of the trade&rsquo;s swaps of the arb&rsquo;s token, at the slot&rsquo;s SOL/USD price. No size is shown when no
                      swap of that token was decoded, or when part of the trade went through another token.
                    </dd>
                  </div>
                  <div>
                    <dt>Live and replay</dt>
                    <dd>
                      The feed reads &ldquo;Live&rdquo; only while the last block it read is under 60 seconds old. If blocks stop arriving, it reads &ldquo;Stopped&rdquo; and
                      says for how long. With saved data it reads &ldquo;Replay&rdquo;, with the date and time being played: the same real arbs, shown as far apart as they
                      landed, from the start again after the last one.
                    </dd>
                  </div>
                </dl>
                <p>The ring on the map marks the arb&rsquo;s token when it is on the map. It is larger for arbs of $1 and up, and larger again from $10.</p>
              </section>

              <section id="prices" aria-labelledby="prices-h">
                <h2 id="prices-h">Prices on the token page</h2>
                <p>
                  The price candles come from CoinGecko, in USD, from the token&rsquo;s most liquid pool. Their size depends on the window, and only candles that lie wholly
                  inside it are drawn. An interval with no swap in that pool has no candle.
                </p>
                <table className="ref">
                  <caption>Candle size per window</caption>
                  <thead>
                    <tr>
                      <th scope="col">Window</th>
                      <th scope="col" className="r">
                        Candle
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {WINDOWS.map((w) => (
                      <tr key={w}>
                        <td>{w}</td>
                        <td className="r">{CANDLES[w].name}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                <h3>When the price moved most</h3>
                <p>
                  Each bucket with a price gets a range: the highest price over the lowest, across the candles that touch the bucket. The measure takes the quarter of those
                  buckets with the widest range and gives the share of arb value that fell in them, next to the share of non-wash volume in the same buckets. Both shares are
                  of the buckets that have a price.
                </p>
                <p>
                  It is shown for the 24-hour and 7-day windows only, when at least 24 buckets have a price and they hold at least $20 of arb value. It says
                  that the two happened together, not that one caused the other.
                </p>
              </section>

              <section id="windows" aria-labelledby="windows-h">
                <h2 id="windows-h">Windows and buckets</h2>
                <p>
                  Every figure covers one wall-clock window: the last hour, 24 hours, 7 days or 30 days, with 24 hours the default. Our data is stored in
                  buckets of {int(bs)} slots, so a window is resolved to whole buckets:
                </p>
                <ol className="plain">
                  <li>
                    &ldquo;Now&rdquo; is the block time of the newest slot with data, <code>as_of</code>. Every page with a window states it under its title, as the window&rsquo;s end.
                  </li>
                  <li>
                    The window takes the whole buckets whose first block falls in <span className="nowrap">[now &minus; window, now]</span>.
                  </li>
                  <li>
                    The newest bucket, still filling, is included up to <code>as_of</code>.
                  </li>
                </ol>
                <p>
                  A bucket&rsquo;s length in seconds follows slot time, which varies.
                  {gaps.length > 0 &&
                    ` In the 24-hour window on this site, the ${int(gaps.length)} gaps between consecutive bucket starts averaged ${int(avgGap)} seconds, about ${int(avgGap / 60)} minutes, and ranged from ${int(Math.min(...gaps))} to ${int(Math.max(...gaps))} seconds.`}{" "}
                  Because only whole buckets count, a window usually covers a little less than its name; each response states what it covered in its <code>window</code>{" "}
                  object (<code>first_slot</code>, <code>last_slot</code>, <code>start_time</code>, <code>end_time</code>, <code>covered_seconds</code>).
                  {W24 && pts.length > 0 && ` The 24-hour window here holds ${int(pts.length)} buckets and covers ${int(W24.covered_seconds)} seconds.`}
                </p>

                {tl && W1 && (
                  <Fig labelledby="tl-cap">
                    <div className="tl" aria-hidden="true">
                      <div className="tl-top">
                        <span style={{ insetInlineStart: tl.cutAt }}>
                          {hms(tl.cutT)}
                          <em>now &minus; 1 hour</em>
                        </span>
                        <span className="end" style={{ insetInlineEnd: 0, textAlign: "end" }}>
                          {hms(tl.end)}
                          <em>
                            now, <code>as_of</code>
                          </em>
                        </span>
                      </div>
                      <div className="tl-strip">
                        <div className="tl-win" style={{ insetInlineStart: tl.cutAt, insetInlineEnd: 0 }} />
                        <div className="tl-b out" style={{ insetInlineStart: 0, width: `calc(${tl.inAt} - 4px)` }}>
                          <span>
                            <span className="nm">Bucket {int(tl.out)}: </span>left out
                          </span>
                        </div>
                        <div className="tl-b in" style={{ insetInlineStart: tl.inAt, insetInlineEnd: 0 }}>
                          <span>
                            <span className="nm">{tl.first === tl.last ? `Bucket ${int(tl.first)}: ` : `Buckets ${int(tl.first)} to ${int(tl.last)}: `}</span>in the window
                          </span>
                        </div>
                        <div className="tl-mark cut" style={{ insetInlineStart: tl.cutAt }} />
                        <div className="tl-mark" style={{ insetInlineEnd: 0 }} />
                      </div>
                      <div className="tl-bot">
                        <span style={{ insetInlineStart: 0 }}>
                          {hms(tl.tOut)}
                          <em>bucket {int(tl.out)} starts</em>
                        </span>
                        <span style={{ insetInlineStart: tl.inAt }}>
                          {hms(tl.tIn)}
                          <em>bucket {int(tl.first)} starts</em>
                        </span>
                      </div>
                    </div>
                    <figcaption id="tl-cap">
                      How the 1-hour window on this site resolved, times in UTC on {date(tl.end)}. Bucket {int(tl.out)} started at {hms(tl.tOut)}, before {hms(tl.cutT)}, so
                      it is left out.{" "}
                      {tl.first === tl.last
                        ? `Bucket ${int(tl.first)} is in: it started at ${hms(tl.tIn)} and is filling up to ${hms(tl.end)}.`
                        : `Buckets ${int(tl.first)} to ${int(tl.last)} are in: the first started at ${hms(tl.tIn)}, the last is filling up to ${hms(tl.end)}.`}{" "}
                      The window covers {int(W1.covered_seconds)} seconds, from slot {int(W1.first_slot)}.
                    </figcaption>
                  </Fig>
                )}

                <p>
                  When retained history starts after the window&rsquo;s start, the response is marked <code>partial: true</code>. Per-bucket series (
                  <code>/tokens/{"{mint}"}/series</code>) have one point per bucket, oldest first, with no gaps: a quiet bucket is present with zeros. The latest arbs of
                  a token take no window: they are the newest arbs in retained history.
                </p>
              </section>

              <section id="schedulers" aria-labelledby="schedulers-h">
                <h2 id="schedulers-h">Block schedulers</h2>
                <p>
                  Each produced block counts toward the scheduler client its leader ran. A client&rsquo;s arb value is the long-tail arb value in the blocks it produced,
                  compared per 1,000 leader slots, so a client that produces more blocks does not look worse for that alone.
                </p>
                <Fig labelledby="sched-cap">
                  <p className="formula small" role="math" aria-label="USD per 1,000 leader slots equals arb value divided by leader slots, times 1,000">
                    <span className="term">
                      <b>USD per 1,000 leader slots</b>
                      <code>usd_per_1000_leader_slots</code>
                    </span>
                    <span className="op" aria-hidden="true">
                      =
                    </span>
                    <span className="term">
                      <b>Arb value</b>
                      <code>arb_value_usd</code>
                    </span>
                    <span className="op" aria-hidden="true">
                      ÷
                    </span>
                    <span className="term">
                      <b>Leader slots</b>
                      <code>leader_slots</code>
                    </span>
                    <span className="op" aria-hidden="true">
                      × 1,000
                    </span>
                  </p>
                  <figcaption id="sched-cap">
                    {big && `${big.client}, 24-hour window: ${n2(big.arb_value_usd)} ÷ ${int(big.leader_slots)} × 1,000 = ${cut4((big.arb_value_usd / big.leader_slots) * 1000)}, published as ${n2(big.usd_per_1000_leader_slots)}. `}
                    Computed from unrounded values, rounded to 2 decimal places.
                  </figcaption>
                </Fig>
                <dl className="defs">
                  <div>
                    <dt>
                      Leader slots{" "}
                      <span className="f">
                        <code>leader_slots</code>
                      </span>
                    </dt>
                    <dd>
                      Slots in the window with a block produced by a leader running the client. <code>leader_slot_share</code> is that count as a percentage of all
                      produced blocks.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Arb value{" "}
                      <span className="f">
                        <code>arb_value_usd</code>
                      </span>
                    </dt>
                    <dd>
                      The long-tail arb value, as defined for tokens, in the blocks the client produced. <code>arb_value_share</code> is its percentage of all long-tail
                      arb value in the window.
                    </dd>
                  </div>
                  <div>
                    <dt>How a leader&rsquo;s client is identified</dt>
                    <dd>
                      Our data records the client each validator reports in periodic snapshots. A leader&rsquo;s client for the window is the one its snapshots
                      reported most often within the window, or its newest snapshot when none falls inside. Names are as our data records them
                      {S &&
                        `; in the 24-hour window here: ${[...S.schedulers]
                          .filter((r) => r.client !== "Unknown")
                          .sort((a, b) => b.leader_slots - a.leader_slots)
                          .map((r) => r.client)
                          .join(", ")}`}
                      . The set is open: new names can appear.
                    </dd>
                  </div>
                  <div>
                    <dt>
                      Unidentified client{" "}
                      <span className="f">
                        <code>Unknown</code>
                      </span>
                    </dt>
                    <dd>
                      Blocks whose leader has no recorded client, an empty client name, or a client id outside our registry (recorded as{" "}
                      <code>Unknown(N)</code>) are grouped as one client, so the shares of all rows sum to 100, up to rounding.
                      {S &&
                        (unknown
                          ? ` In the 24-hour window here, this group holds ${int(unknown.leader_slots)} leader slots (${pct2(unknown.leader_slot_share)}).`
                          : " In the 24-hour window here, the group is empty.")}
                    </dd>
                  </div>
                </dl>
              </section>

              <section id="validators" aria-labelledby="validators-h">
                <h2 id="validators-h">Validators</h2>
                <p>
                  An arb counts toward the validator that led its slot. The figure says how much arb value was in the blocks a validator produced. It is value the trades
                  left in the pools, not money the validator took, and the searchers kept the part they did not pay in fees and tips.
                </p>
                <p>
                  Arb value per 1,000 leader slots is computed as for schedulers. A validator with few slots in the window can get a very high or a very low rate from one
                  arb, so only validators with at least {int(MIN_SLOTS)} leader slots are
                  compared by rate.
                </p>
                <p>
                  A validator&rsquo;s name is the one it published about itself on chain. Nobody checks those names, and a validator without one is shown by its
                  identity address. Client, country, city and stake come from our periodic validator snapshots: the client as for schedulers, the rest from the newest one,
                  not an average over the window. The place is that of the validator&rsquo;s IP address, which can be wrong.
                  A region is a hub with the towns within 55 km of it, or a single city where there is no hub.
                </p>
              </section>

              <section id="sources"  aria-labelledby="sources-h">
                <h2 id="sources-h">Sources and updates</h2>
                <dl className="defs">
                  <div>
                    <dt>Our data, by Yuca</dt>
                    <dd>
                      Arbs, volume, wash volume, pools, block schedulers and validators. Arbs and same-pool wash trades are classified block by block for the whole chain
                      and served as precomputed aggregates through the Atlas API. The Atlas reads those aggregates and runs no query of its own.
                    </dd>
                  </div>
                  <div>
                    <dt>CoinGecko</dt>
                    <dd>
                      Token names, symbols, logos and types, pool names and liquidity, holders, market data (market cap, fully diluted valuation, price), price candles, and
                      the data behind the long-tail classification. CoinGecko also has names for many tokens it has no coin for; a token it has no name for shows its mint.
                    </dd>
                  </div>
                </dl>
                <table className="ref">
                  <caption>How often the API recomputes each aggregate</caption>
                  <thead>
                    <tr>
                      <th scope="col">Figures</th>
                      <th scope="col" className="r">
                        Recomputed at least every
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr>
                      <td>1h window</td>
                      <td className="r">60 s</td>
                    </tr>
                    <tr>
                      <td>24h window</td>
                      <td className="r">5 min</td>
                    </tr>
                    <tr>
                      <td>7d and 30d windows</td>
                      <td className="r">30 min</td>
                    </tr>
                    <tr>
                      <td>Latest arbs of a token</td>
                      <td className="r">60 s</td>
                    </tr>
                  </tbody>
                </table>
                <p>
                  The API reads new blocks every 15 seconds, and each response carries <code>Cache-Control: max-age</code> and <code>Age</code>.{" "}
                  {snapshot && asOf
                    ? `The pages on this site are one fixed edition: our snapshot up to ${dateTimeSec(asOf)} UTC${cgDate ? ` and CoinGecko data from ${cgDate}` : ""}.`
                    : "The pages on this site read the API as they load, and each states the time its data runs to."}
                </p>
                {ex && W24 && exRate != null && (
                  <>
                    <h3>Citing a figure</h3>
                    <p>Give the metric, the token or client, the window with its end time, and the source. For example:</p>
                    <p className="cite">
                      Leakage of ${n2(exRate)} per $1,000 of non-wash volume for {exName} (<span className="mono">{ex.mint}</span>), 24-hour window ending{" "}
                      {dateTimeSec(W24.end_time)} UTC (slots {int(W24.first_slot)} to {int(W24.last_slot)}). Long Tail MEV Atlas, by Yuca.
                    </p>
                  </>
                )}
              </section>

              <section id="limits" aria-labelledby="limits-h">
                <h2 id="limits-h">Known limits</h2>
                <ul className="plain">
                  <li>
                    <strong>Rounding.</strong> USD amounts, rates and shares are published to 2 decimal places. A single arb worth less than half a cent reads $0.00
                    {zero && zp ? (
                      <>
                        : an arb on {exName}
                        {cg?.symbol ? ` (${cg.symbol})` : ""}, <span className="mono">{`${zero.signature.slice(0, 6)}…${zero.signature.slice(-6)}`}</span>, took{" "}
                        {fmt({}, BigInt(zero.profit_atomic))} {zp[0] === "SOL" ? "lamports" : `atomic units of ${zp[0]}`} ({units(zero.profit_atomic, zp[1])} {zp[0]}).
                      </>
                    ) : (
                      "."
                    )}{" "}
                    A leakage under $0.005 per $1,000 reads 0.00; recomputing it from the published arb value and volume gives more digits, with their rounding.
                  </li>
                  <li>
                    <strong>Gross profit.</strong> Arb value does not subtract transaction fees or tips, so it overstates what searchers kept.
                  </li>
                  <li>
                    <strong>Missing price stamps.</strong> An arb with no SOL/USD stamp adds $0 to arb value.
                  </li>
                  <li>
                    <strong>Decoded venues only.</strong> An arb needs at least two decoded swap legs, and volume counts only decoded swaps. The set of decoded venues
                    grows as new ones are added.
                  </li>
                  <li>
                    <strong>Wash trading.</strong> Only same-pool round trips inside one transaction are removed. Wash trading spread across pools or transactions stays
                    in non-wash volume.
                  </li>
                  <li>
                    <strong>Unidentified pools.</strong> Swap legs whose pool could not be identified count toward volume but are not listed as pools and do not
                    count in <code>pool_count</code>. When the pool&rsquo;s state account cannot be derived, the pool is listed under its lowest-sorted vault token
                    account.
                  </li>
                  <li>
                    <strong>Pool figures include wash.</strong> A pool&rsquo;s volume and swap count include wash legs, since the per-pool rollup has no wash split.
                    Across the listed pools, volume sums to the token&rsquo;s non-wash plus wash volume, less legs on unidentified pools.
                  </li>
                  <li>
                    <strong>Approximate searcher counts.</strong> <code>unique_searchers</code> is exact up to 65,536 and an estimate above. It counts fee payers, so one
                    operator using several fee payers counts several times.
                  </li>
                  <li>
                    <strong>Windows are whole buckets.</strong> A window covers a little less than its name, and the 1-hour window can hold as little as one bucket
                    {W1 ? ` (it covers ${int(W1.covered_seconds)} seconds on this site)` : ""}. Two requests made minutes apart can reflect different{" "}
                    <code>as_of</code> times, so a ranking can shift between pages.
                  </li>
                  {M && (
                    <li>
                      <strong>History.</strong> In this edition, retained history starts on {dateTimeSec(M.coverage_start.time)} UTC (epoch {M.coverage_start.epoch}). A
                      window that reaches further back is partial, and its page says how much it covers
                      {W30?.partial ? `: the 30-day window covers ${span(W30.covered_seconds)} of its 30 days (${Math.round((W30.covered_seconds / 2592000) * 100)}%).` : "."}
                    </li>
                  )}
                  <li>
                    <strong>Only Jito tips are recorded.</strong> Tips to other landing services are missing from costs and from{" "}
                    <Link className="link" href="/landing">
                      How arbs land
                    </Link>
                    , and nothing in the data says how many arbs paid one.
                  </li>
                </ul>
              </section>
            </article>
          </div>
        </div>
      </main>
      <SiteFooter
        method={false}
        sources={`Arbitrage and volume: our data${asOf ? `, up to ${dateTimeSec(asOf)} UTC` : ""}. Names, symbols, logos and market data: CoinGecko${cgDate ? `, ${cgDate}` : ""}.`}
      />
    </div>
  );
}

export default function Page() {
  return (
    <Suspense fallback={<main id="main" className="loading" />}>
      <Methodology />
    </Suspense>
  );
}
