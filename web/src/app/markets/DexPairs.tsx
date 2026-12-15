import type { CSSProperties } from "react";
import { dexName, exact, int, money, pct } from "@/format";
import type { Schemas } from "@/lib/atlasApi";
import { type Flow, arbs, flows, matrix } from "./markets";

/// DEXes named in the matrix and in the ranking, and pairs in the phone's list.
const IN_MATRIX = 7;
const IN_RANK = 8;
const IN_LIST = 12;

type Pairs = Schemas["DexPair"][];

const label = (f: Flow) => (f.dexes.length > 1 ? `Other (${f.dexes.length})` : dexName(f.dexes[0]));
/// How strong a cell's fill is: the square root keeps the small pairs apart from the empty ones.
const tone = (v: number, max: number) => ({ "--tone": `${v > 0 ? Math.round(6 + 49 * Math.sqrt(v / max)) : 0}%` }) as CSSProperties;

/// Two-leg arbs by the DEX bought on (rows) and sold on (columns), in one order on both axes, so a
/// pair and its reverse mirror each other across the outlined diagonal. A narrow panel shows the
/// same pairs as a ranked list.
export function PairMatrix({ pairs, total }: { pairs: Pairs; total: number }) {
  const groups = flows(pairs, IN_MATRIX);
  const cells = matrix(pairs, groups);
  const max = Math.max(...cells.flat().map((c) => c.usd));
  const top = pairs.slice(0, IN_LIST);
  const left = pairs.length - top.length;
  return (
    <div className="pairs">
      <table className="matrix">
        <caption className="sr-only">Two-leg arb value by the DEX the token was bought on (rows) and the DEX it was sold on (columns)</caption>
        <thead>
          <tr>
            <th className="axis" rowSpan={2} scope="col">
              Bought on <span aria-hidden="true">↓</span>
            </th>
            <th className="axis" colSpan={groups.length} scope="colgroup">
              Sold on <span aria-hidden="true">→</span>
            </th>
            <td />
          </tr>
          <tr>
            {groups.map((g) => (
              <th key={g.dexes[0]} scope="col">
                {label(g)}
              </th>
            ))}
            <th scope="col">All bought</th>
          </tr>
        </thead>
        <tbody>
          {groups.map((row, i) => (
            <tr key={row.dexes[0]}>
              <th scope="row">{label(row)}</th>
              {groups.map((col, j) => {
                const c = cells[i][j];
                const lead = i !== j && c.usd > cells[j][i].usd;
                return (
                  <td
                    key={col.dexes[0]}
                    className={`cell${i === j ? " same" : ""}${lead ? " lead" : ""}`}
                    style={tone(c.usd, max)}
                    title={`Bought on ${label(row)}, sold on ${label(col)}: ${exact(c.usd)} over ${arbs(c.arbs)}`}
                  >
                    {c.usd >= 0.005 ? money(c.usd) : c.arbs > 0 ? "<$0.01" : <span className="sr-only">None</span>}
                  </td>
                );
              })}
              <td title={exact(row.buy)}>{money(row.buy)}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <th scope="row">All sold</th>
            {groups.map((g) => (
              <td key={g.dexes[0]} title={exact(g.sell)}>
                {money(g.sell)}
              </td>
            ))}
            <td title={exact(total)}>{money(total)}</td>
          </tr>
        </tfoot>
      </table>
      <p className="read">
        Stronger color is more value. <b>Bold</b> marks the direction worth more than its reverse; outlined cells buy and sell on the same DEX.
      </p>

      <ol className="pair-list">
        {top.map((p) => (
          <li key={`${p.buy_dex}>${p.sell_dex}`}>
            <span>
              {dexName(p.buy_dex)} <span aria-hidden="true">→</span>
              <span className="sr-only">, sold on</span> {dexName(p.sell_dex)}
            </span>
            <b title={exact(p.arb_value_usd)}>{money(p.arb_value_usd)}</b>
            <span className="bar" aria-hidden="true">
              <i style={{ width: `${(p.arb_value_usd / top[0].arb_value_usd) * 100}%` }} />
            </span>
            <span className="muted">{arbs(p.arb_count)}</span>
          </li>
        ))}
        {left > 0 && (
          <li className="rest">
            <span>{int(left)} other pairs</span>
            <b>{money(pairs.slice(IN_LIST).reduce((s, p) => s + p.arb_value_usd, 0))}</b>
          </li>
        )}
      </ol>
    </div>
  );
}

/// Two-leg arb value by DEX, each arb's value split evenly between its two legs.
export function DexRank({ pairs, total }: { pairs: Pairs; total: number }) {
  const rows = flows(pairs, IN_RANK);
  const max = Math.max(...rows.map((f) => f.buy + f.sell));
  return (
    <>
      <ul className="keys" aria-label="Bar parts">
        <li>
          <i aria-hidden="true" style={{ background: "var(--arb)" }} />
          Bought on
        </li>
        <li>
          <i aria-hidden="true" style={{ background: "var(--arb-soft)" }} />
          Sold on
        </li>
      </ul>
      <ol className="rank">
        {rows.map((f) => {
          const v = (f.buy + f.sell) / 2;
          return (
            <li key={f.dexes[0]} title={`Bought on ${label(f)}: ${exact(f.buy / 2)}; sold on it: ${exact(f.sell / 2)}`}>
              <span>{label(f)}</span>
              <b>{money(v)}</b>
              <span className="bar" aria-hidden="true">
                <i style={{ width: `${(f.buy / max) * 100}%` }} />
                <i className="soft" style={{ width: `${(f.sell / max) * 100}%` }} />
              </span>
              <span className="muted">{pct(v / total)}</span>
              <span className="sr-only">
                {exact(f.buy / 2)} bought, {exact(f.sell / 2)} sold
              </span>
            </li>
          );
        })}
      </ol>
    </>
  );
}
