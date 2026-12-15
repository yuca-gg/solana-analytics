"use client";

import { type KeyboardEvent, type PointerEvent, useState } from "react";
import { dayTime, exact, hm, money } from "@/format";
import type { ArbBucket } from "@/lib/atlas";

const MIN = 60e3;
const STEPS = [10, 15, 30, 60, 120, 180, 240, 360, 720, 1440, 2880, 4320, 10080].map((m) => m * MIN);
const day = new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", day: "numeric", month: "short" });

/// A round step that splits `max` in at most four.
function yStep(max: number) {
  const p = 10 ** Math.floor(Math.log10(max / 3));
  return [1, 2, 2.5, 5, 10].map((k) => k * p).find((s) => max / s <= 4)!;
}

/// Arb value per bucket, the back-run part at the base and the rest above it. The line over the
/// chart is the key and the reading: the window's totals, or the bucket under the pointer or picked
/// with the arrow keys.
export function ArbBars({ buckets, end }: { buckets: ArbBucket[]; end: number }) {
  const [at, setAt] = useState<number | null>(null);
  const n = buckets.length;
  const max = Math.max(...buckets.map((b) => b[1]));
  const total = buckets.reduce((s, b) => [s[0] + b[1], s[1] + b[2]], [0, 0]);
  const [value, backrun] = at == null ? total : [buckets[at][1], buckets[at][2]];
  const until = (i: number) => (i + 1 < n ? buckets[i + 1][0] : end);
  const when = at == null ? "Whole window" : `${dayTime(buckets[at][0])} to ${hm(until(at))} UTC`;

  const step = max > 0 ? yStep(max) : 1;
  const top = Math.max(1, Math.ceil(max / step)) * step;
  const ticks = Array.from({ length: Math.round(top / step) + 1 }, (_, i) => i * step);
  const t0 = buckets[0][0];
  const tStep = STEPS.find((s) => (end - t0) / s <= 5) ?? STEPS[STEPS.length - 1];
  /// Where a time falls across the bars, 0 to 1: buckets are equal in slots, so a little apart in time.
  const x = (t: number) => {
    const i = buckets.findLastIndex((b) => b[0] <= t);
    return (i + (t - buckets[i][0]) / Math.max(1, until(i) - buckets[i][0])) / n;
  };
  const times: [label: string, at: number][] = [];
  // A handful of wide bars (the 1-hour window) are each named; more share round times.
  if (n < 5) buckets.forEach((b, i) => times.push([`${hm(b[0])} to ${hm(until(i))}`, (i + 0.5) / n]));
  else for (let t = Math.ceil(t0 / tStep) * tStep; t < end; t += tStep) times.push([tStep >= 1440 * MIN ? day.format(t) : hm(t), x(t)]);

  const point = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    setAt(Math.min(n - 1, Math.max(0, Math.floor(((e.clientX - r.left) / r.width) * n))));
  };
  const key = (e: KeyboardEvent) => {
    const to = { ArrowLeft: at == null ? n - 1 : Math.max(0, at - 1), ArrowRight: at == null ? 0 : Math.min(n - 1, at + 1), Home: 0, End: n - 1, Escape: null }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    setAt(to);
  };
  return (
    <div className="arb-bars">
      <p className="reading" aria-live="polite">
        <span className="when">{when}</span>
        <span>
          <i style={{ background: "var(--arb)" }} aria-hidden="true" />
          Back-runs <b title={exact(backrun)}>{money(backrun)}</b>
        </span>
        <span>
          <i style={{ background: "var(--arb-soft)" }} aria-hidden="true" />
          Other arbs <b title={exact(value - backrun)}>{money(Math.max(0, value - backrun))}</b>
        </span>
      </p>
      <div className="plot" tabIndex={0} role="group" aria-label={`Arb value over time, ${n} bars. Use the left and right arrow keys to read each one.`} onKeyDown={key} onBlur={() => setAt(null)}>
        <div className="grid" aria-hidden="true">
          {ticks.map((v) => (
            <span key={v} style={{ bottom: `${(v / top) * 100}%` }}>
              <em>{money(v).replace(/(\.\d*?)0+(?=\D*$)/, "$1").replace(/\.(?=\D*$)/, "")}</em>
            </span>
          ))}
        </div>
        <div className="bars" style={{ gap: n > 60 ? "1px" : "2px" }} aria-hidden="true" onPointerMove={point} onPointerDown={point} onPointerCancel={() => setAt(null)} onPointerLeave={(e) => e.pointerType !== "touch" && setAt(null)}>
          {buckets.map(([t, v, b], i) => (
            <div key={t} className={i === at ? "on" : undefined}>
              <i style={{ height: `${((v - b) / top) * 100}%`, background: "var(--arb-soft)" }} />
              <i style={{ height: `${(b / top) * 100}%`, background: "var(--arb)" }} />
            </div>
          ))}
        </div>
        <div className="times" aria-hidden="true">
          {times
            .filter(([, p]) => p > 0.04 && p < 0.96)
            .map(([label, p]) => (
              <span key={p} style={{ insetInlineStart: `${p * 100}%` }}>
                {label}
              </span>
            ))}
        </div>
      </div>
    </div>
  );
}
