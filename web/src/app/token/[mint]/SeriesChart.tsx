"use client";

import { useEffect, useRef } from "react";
import { el, h, onPoint, onWidth } from "@/components/svg";
import { dayTime, exact, hm, int, leak, money } from "@/format";
import { CANDLES, type Candle } from "@/lib/candles";
import type { TimeWindow } from "@/lib/windows";
import { type Bucket, niceStep, points, priceTicks, px, stretches } from "./series";

// Over the window, on one time axis: the price in candles, the arb value per bucket and the non-wash
// volume per bucket. Hover, tap or the arrow keys read out a moment: its candle and its bucket.

function niceMax(v: number): [number, number] {
  if (v <= 0) return [1, 3]; // nothing to scale: only the $0 line
  const s = niceStep(v / 3);
  return [s * Math.ceil(v / s), s];
}
/// Time ticks: the shortest step, on round UTC times, that keeps the labels apart at this width.
const STEPS = [5, 10, 15, 30, 60, 120, 180, 240, 360, 720, 1440, 2880, 10080].map((m) => m * 60e3);

export function SeriesChart({ buckets, end, candles, w }: { buckets: Bucket[]; end: string; candles: Candle[]; w: TimeWindow }) {
  const host = useRef<HTMLDivElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const liveRef = useRef<HTMLParagraphElement>(null);

  useEffect(() => {
    const chart = host.current!;
    const tip = tipRef.current!;
    const P = points(buckets, end).map((p) => ({ ...p, from: Date.parse(p.t), to: Date.parse(p.end) }));
    if (!P.length) return;
    const size = CANDLES[w].secs * 1000;
    const t0 = P[0].from;
    const tN = Date.parse(end);
    const S = stretches([...P.map((p) => p.from), ...candles.flatMap(([t]) => [t, t + size])], t0, tN);
    let sel = -1;
    let geo: { Wd: number; x: (ms: number) => number; hi: SVGRectElement; hair: SVGLineElement } | null = null;

    function show(i: number) {
      if (!geo) return;
      sel = i;
      const mid = (S[i][0] + S[i][1]) / 2;
      const p = P.find((q) => mid >= q.from && mid <= q.to)!;
      const c = candles.find(([t]) => mid >= t && mid < t + size);
      const { x } = geo;
      geo.hi.setAttribute("x", String(x(p.from)));
      geo.hi.setAttribute("width", String(Math.max(1, x(p.to) - x(p.from))));
      const cx = x(c ? c[0] + size / 2 : mid);
      geo.hair.setAttribute("x1", String(cx));
      geo.hair.setAttribute("x2", String(cx));
      geo.hi.setAttribute("visibility", "visible");
      geo.hair.setAttribute("visibility", "visible");
      const list = (title: string, rows: [string, string][]) => [h("h3", { textContent: title }), h("dl", null, ...rows.flatMap(([k, v]) => [h("dt", { textContent: k }), h("dd", { textContent: v })]))];
      const bucket = `${dayTime(p.from)} to ${hm(p.to)} UTC${p.last ? ", still filling" : ""}`;
      const candle = c && `${dayTime(c[0])} to ${hm(c[0] + size)} UTC`;
      tip.replaceChildren(
        ...(c
          ? list(`Price, ${candle}`, [
              ["Open", px(c[1])],
              ["High", px(c[2])],
              ["Low", px(c[3])],
              ["Close", px(c[4])],
            ])
          : candles.length
            ? list(`No candle at ${hm(mid)} UTC`, [])
            : []),
        ...list(`Bucket, ${bucket}`, [
          ["Arb value", exact(p.a)],
          ["Arbs", int(p.n)],
          ["Leakage per $1,000", p.l == null ? "No volume" : p.a > 0 ? leak(p.l) : "$0"],
          ["Non-wash volume", exact(p.v)],
        ]),
      );
      const tw = tip.offsetWidth;
      tip.style.left = `${Math.max(0, cx + 16 + tw > geo.Wd ? cx - 16 - tw : cx + 16)}px`;
      // On a phone the readout covers the whole plot, so it opens under the time axis instead.
      tip.style.top = geo.Wd < 500 ? `${chart.clientHeight}px` : "";
      tip.classList.add("on");
      liveRef.current!.textContent = `${c ? `${candle}: price ${px(c[1])} to ${px(c[4])}, low ${px(c[3])}, high ${px(c[2])}. ` : ""}Bucket ${bucket}: arb value ${exact(p.a)}, ${int(p.n)} arbs, non-wash volume ${exact(p.v)}`;
    }
    function hide() {
      sel = -1;
      tip.classList.remove("on");
      geo?.hi.setAttribute("visibility", "hidden");
      geo?.hair.setAttribute("visibility", "hidden");
    }

    function draw() {
      if (!chart.clientWidth) return;
      const Wd = chart.clientWidth;
      const wide = Wd >= 700;
      const R = 6;
      const GAP = 42;
      const pH = candles.length ? (wide ? 210 : 170) : 0;
      const aTop = 28 + (pH ? pH + GAP : 0);
      const aH = wide ? 130 : 110;
      const vTop = aTop + aH + GAP;
      const vH = wide ? 76 : 70;
      const bottom = vTop + vH;
      const H = bottom + 28;

      chart.querySelector("svg")?.remove();
      const svg = el("svg", { viewBox: `0 0 ${Wd} ${H}`, height: H, "aria-hidden": "true" });
      chart.prepend(svg);

      // A little air over the highest and under the lowest price.
      const low = Math.min(...candles.map((c) => c[3]));
      const high = Math.max(...candles.map((c) => c[2]));
      const pad = (high / low) ** 0.06 * 1.002;
      const [lo, hi] = [low / pad, high * pad];
      const [aMax, aStep] = niceMax(Math.max(...P.map((p) => p.a)));
      const [vMax, vStep] = niceMax(Math.max(...P.map((p) => p.v)));
      const steps = (max: number, step: number) => Array.from({ length: Math.round(max / step) + 1 }, (_, i) => i * step);
      const usd = (v: number) => (v === 0 ? "$0" : money(v));
      const prices = candles.length ? priceTicks(lo, hi) : [];
      // The left margin fits the widest label: a price can run to a dozen digits.
      const probe = el("text", { class: "ax" }, svg);
      const Lm = Math.max(
        ...[...prices.map(px), ...steps(aMax, aStep).map(usd), ...steps(vMax, vStep).map(usd)].map((s) => {
          probe.textContent = s;
          return Math.ceil(probe.getComputedTextLength()) + 10;
        }),
      );
      probe.remove();
      const pw = Wd - Lm - R;
      const x = (ms: number) => Lm + ((ms - t0) / (tN - t0)) * pw;

      const mark = el("rect", { y: 22, width: 1, height: bottom - 22, fill: "var(--veil)", visibility: "hidden" }, svg);
      const row = (top: number, title: string, unit: string, ticks: number[], y: (v: number) => number, label: (v: number) => string) => {
        el("text", { x: Lm, y: top - 11, class: "ttl" }, svg, title);
        el("text", { x: Wd - R, y: top - 11, class: "unit", "text-anchor": "end" }, svg, unit);
        for (const v of ticks) {
          el("line", { x1: Lm, x2: Wd - R, y1: y(v), y2: y(v), stroke: "var(--rule)" }, svg);
          el("text", { x: Lm - 8, y: y(v) + 4, class: "ax", "text-anchor": "end" }, svg, label(v));
        }
        return y;
      };

      if (candles.length) {
        const y = row(28, "Price", "USD, log scale", prices, (v) => 28 + (Math.log(hi / v) / Math.log(hi / lo)) * pH, px);
        const bw = Math.max(1, Math.min(14, (x(t0 + size) - Lm) * 0.7));
        let wicks = "";
        let bodies = "";
        for (const [t, o, hh, ll, c] of candles) {
          const cx = x(t + size / 2);
          const top = y(Math.max(o, c));
          wicks += `M${cx} ${y(hh)}V${y(ll)}`;
          bodies += `M${cx - bw / 2} ${top}h${bw}v${Math.max(1, y(Math.min(o, c)) - top)}h${-bw}z`;
        }
        el("path", { d: wicks, stroke: "var(--qty)", "stroke-width": 1 }, svg);
        el("path", { d: bodies, fill: "var(--qty)" }, svg);
      }

      // Columns as wide as their bucket: a gap between neighbours while there is room for one, a
      // rounded data end, square on the baseline.
      const columns = (top: number, ht: number, title: string, max: number, step: number, value: (p: (typeof P)[number]) => number, fill: string) => {
        const y = row(top, title, "USD per bucket", steps(max, step), (v) => top + ht - (v / max) * ht, usd);
        for (const p of P) {
          const v = value(p);
          if (v <= 0) continue;
          const span = x(p.to) - x(p.from);
          const g = span >= 4 ? Math.min(2, span * 0.25) : 0;
          const bw = Math.max(1, span - g);
          const hh = Math.max(top + ht - y(v), 1.5);
          // A bucket this wide (the 1h window has two) is a step, not a slab of colour.
          if (span > 60) {
            el("rect", { x: x(p.from) + g / 2, y: top + ht - hh, width: bw, height: hh, fill, "fill-opacity": 0.22 }, svg);
            el("rect", { x: x(p.from) + g / 2, y: top + ht - hh, width: bw, height: 2, fill }, svg);
            continue;
          }
          const r = Math.min(3, bw / 2, hh);
          el("path", { d: `M${x(p.from) + g / 2} ${top + ht}v${-(hh - r)}q0 ${-r} ${r} ${-r}h${bw - 2 * r}q${r} 0 ${r} ${r}v${hh - r}z`, fill }, svg);
        }
      };
      columns(aTop, aH, "Arb value", aMax, aStep, (p) => p.a, "var(--arb)");
      columns(vTop, vH, "Non-wash volume", vMax, vStep, (p) => p.v, "var(--qty)");

      // Time axis, UTC: a date at midnight, a time otherwise.
      const fit = Math.max(2, Math.floor(pw / (wide ? 90 : 64)));
      const every = STEPS.find((st) => (tN - t0) / st <= fit) ?? STEPS[STEPS.length - 1];
      for (let ms = Math.ceil(t0 / every) * every; ms <= tN; ms += every) {
        const tx = x(ms);
        el("line", { x1: tx, x2: tx, y1: bottom, y2: bottom + 5, stroke: "var(--rule-strong)" }, svg);
        // A label near an edge leans inwards, so none is cut off.
        const anchor = tx > Wd - 24 ? "end" : "middle";
        el("text", { x: anchor === "end" ? Wd : tx, y: bottom + 20, class: "ax", "text-anchor": anchor }, svg, ms % 86400e3 === 0 ? dayTime(ms).replace(/,? 00:00/, "") : hm(ms));
      }

      const hair = el("line", { y1: 22, y2: bottom, stroke: "var(--ink-muted)", visibility: "hidden" }, svg);
      geo = { Wd, x, hi: mark, hair };
      const hit = el("rect", { x: Lm, y: 22, width: pw, height: bottom - 22, fill: "transparent" }, svg);
      const at = (e: MouseEvent) => {
        const ms = t0 + ((e.clientX - svg.getBoundingClientRect().left - Lm) / pw) * (tN - t0);
        return S.findIndex(([a, b]) => ms >= a && ms <= b);
      };
      const point = (e: MouseEvent) => {
        const i = at(e);
        if (i < 0) hide();
        else if (i !== sel) show(i);
      };
      onPoint(hit, point);
      hit.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && hide());
      if (sel >= 0) show(sel);
    }

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") return hide();
      const last = S.length - 1;
      const next = e.key === "ArrowRight" ? Math.min(last, sel + 1) : e.key === "ArrowLeft" ? (sel < 0 ? last : Math.max(0, sel - 1)) : e.key === "Home" ? 0 : e.key === "End" ? last : null;
      if (next == null) return;
      e.preventDefault();
      show(next);
    };
    chart.addEventListener("keydown", onKey);
    chart.addEventListener("blur", hide);
    const stop = onWidth(chart, draw);
    return () => {
      stop();
      hide();
      chart.removeEventListener("keydown", onKey);
      chart.removeEventListener("blur", hide);
    };
  }, [buckets, end, candles, w]);

  return (
    <>
      <div className="chart" ref={host} tabIndex={0} role="group" aria-label={`${candles.length ? "Price, arb" : "Arb"} value and volume over the window`} aria-describedby="chart-help">
        <div className="tip" ref={tipRef} aria-hidden="true" />
      </div>
      <p className="sr-only" id="chart-help">
        Use the left and right arrow keys to step through the window. The same figures are in the tables below the chart.
      </p>
      <p className="sr-only" role="status" ref={liveRef} />
    </>
  );
}
