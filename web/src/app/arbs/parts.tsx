import type { CSSProperties } from "react";
import { exact, hm, int, money, pct2 } from "@/format";
import { ValueChart } from "./ValueChart";
import { type Column, type Parts, share } from "./calc";

// What the arbs, landing and searchers pages draw the same way. Their shared rules are in page.css.

export const BACKRUNS: Parts = { whole: "Arb value", first: "Back-runs", rest: "Other arbs", colors: ["var(--arb)", "var(--arb-soft)"] };

/// One side of a pair: a percent, and the amount it stands for. Null where there is nothing to share.
export type Side = [part: number, text: string] | null;

/// Two percents of the same rows back to back, on one scale: the left in neutral, the right in the
/// arb colour unless it is not arb value.
export function Pairs({ caption, heads, rows, value = true }: { caption: string; heads: [string, string, string]; rows: { label: string; left: Side; right: Side }[]; value?: boolean }) {
  const max = Math.max(1, ...rows.flatMap((r) => [r.left?.[0] ?? 0, r.right?.[0] ?? 0]));
  const side = (cls: string, s: Side) => (
    <td className={cls}>
      <div>
        <span>
          <b>{s == null ? "None" : s[0] > 0 && s[0] < 0.005 ? "<0.01%" : pct2(s[0])}</b>
          {s && <small>{s[1]}</small>}
        </span>
        {s != null && s[0] > 0 && <i aria-hidden="true" style={{ "--part": s[0] / max } as CSSProperties} />}
      </div>
    </td>
  );
  return (
    <table className={value ? "shares" : "shares plain"}>
      <caption className="sr-only">{caption}</caption>
      <thead>
        <tr>
          {heads.map((h) => (
            <th key={h} scope="col">
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.label}>
            {side("n", r.left)}
            <th scope="row">{r.label}</th>
            {side("v", r.right)}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/// The bands' shares of the count and of the value.
export function Shares({ caption, what, band, bands }: { caption: string; what: string; band: string; bands: { label: string; arb_count: number; arb_value_usd: number }[] }) {
  const arbs = bands.reduce((s, b) => s + b.arb_count, 0);
  const value = bands.reduce((s, b) => s + b.arb_value_usd, 0);
  return (
    <Pairs
      caption={caption}
      heads={[`Share of ${what}`, band, "Share of value"]}
      rows={bands.map((b) => ({ label: b.label, left: [share(b.arb_count, arbs), int(b.arb_count)], right: [share(b.arb_value_usd, value), money(b.arb_value_usd)] }))}
    />
  );
}

/// With this many buckets or fewer, as in the 1-hour window, the series is a list, not a chart.
const FEW = 6;

/// The series when it is only a few buckets long: every figure, with the split drawn beside it.
function FewBuckets({ cols, parts }: { cols: Column[]; parts: Parts }) {
  const max = Math.max(...cols.map((c) => c[3]));
  return (
    <table className="tbl few">
      <caption className="sr-only">
        {parts.whole} by bucket, split into {parts.first} and {parts.rest}
      </caption>
      <thead>
        <tr>
          <th className="l" scope="col">
            Time, UTC
          </th>
          <th className="split" aria-hidden="true" />
          <th scope="col">{parts.whole}</th>
          <th scope="col">{parts.first}</th>
          <th scope="col">Arbs</th>
        </tr>
      </thead>
      <tbody>
        {cols.map(([start, end, arbs, value, first], i) => (
          <tr key={start}>
            <th scope="row">
              {hm(start)} to {hm(end)}
              {i === cols.length - 1 && <small>Still filling</small>}
            </th>
            <td className="split" aria-hidden="true">
              <div className="bar">
                <i style={{ width: `${share(first, max)}%`, background: parts.colors[0] }} />
                <i style={{ width: `${share(value - first, max)}%`, background: parts.colors[1] }} />
              </div>
            </td>
            <td>{exact(value)}</td>
            <td>{exact(first)}</td>
            <td>{int(arbs)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export const Keys = ({ parts }: { parts: Parts }) => (
  <ul className="keys">
    {[parts.first, parts.rest].map((name, i) => (
      <li key={name}>
        <i style={{ background: parts.colors[i] }} />
        {name}
      </li>
    ))}
  </ul>
);

/// Dollars over the window in two parts, with their key.
export const Series = ({ cols, parts }: { cols: Column[]; parts: Parts }) => (
  <>
    <Keys parts={parts} />
    {cols.length > FEW ? <ValueChart cols={cols} parts={parts} /> : <FewBuckets cols={cols} parts={parts} />}
  </>
);
