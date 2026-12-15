"use client";

import { useEffect, useId, useRef } from "react";
import { el, h, onPoint, onWidth } from "@/components/svg";
import { dayTime, exact, hm, int, money, pct, span } from "@/format";
import { median } from "@/lib/atlas";
import { type Column, type Parts, group } from "./calc";

// Dollars over the window, a column per bucket in two parts: the first on the baseline, the rest on top.
// Neighbouring buckets are added up where they would be too thin to see. Hover, tap or the arrow keys
// show a column's figures.

const MIN_SLOT = 5;
const STEPS = [60, 120, 180, 240, 360, 720, 1440, 2880, 4320, 10080].map((m) => m * 60e3);

function nice(v: number): [number, number] {
  if (v <= 0) return [1, 1];
  const p = 10 ** Math.floor(Math.log10(v / 3));
  const s = [1, 2, 2.5, 5, 10].map((k) => k * p).find((x) => x >= v / 3)!;
  return [s * Math.ceil(v / s), s];
}

export function ValueChart({ cols, parts }: { cols: Column[]; parts: Parts }) {
  const help = useId();
  const host = useRef<HTMLDivElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const liveRef = useRef<HTMLParagraphElement>(null);

  useEffect(() => {
    const chart = host.current!;
    const tip = tipRef.current!;
    let sel = -1;
    let shown: Column[] = [];
    let geo: { W: number; L: number; slot: number; hi: SVGRectElement } | null = null;

    const hide = () => {
      sel = -1;
      tip.classList.remove("on");
      geo?.hi.setAttribute("visibility", "hidden");
    };
    const show = (i: number) => {
      if (!geo) return;
      sel = i;
      const { W, L, slot, hi } = geo;
      const [start, end, arbs, value, first] = shown[i];
      hi.setAttribute("x", String(L + i * slot));
      hi.setAttribute("visibility", "visible");
      const when = `${dayTime(start)} to ${hm(end)} UTC${i === shown.length - 1 ? ", still filling" : ""}`;
      const key = (color: string) => {
        const k = h("i", null);
        k.style.background = color;
        return k;
      };
      const dl = h("dl", null);
      for (const [name, text, mark] of [
        [parts.whole, exact(value), null],
        [parts.first, `${exact(first)} (${pct(value > 0 ? first / value : 0)})`, key(parts.colors[0])],
        [parts.rest, exact(value - first), key(parts.colors[1])],
        ["Arbs", int(arbs), null],
      ] as const)
        dl.append(h("dt", null, mark, name), h("dd", { textContent: text }));
      tip.replaceChildren(h("p", { textContent: when }), dl);
      const w = tip.offsetWidth;
      const x = L + (i + 0.5) * slot;
      tip.style.left = `${Math.max(0, x + 14 + w > W ? x - 14 - w : x + 14)}px`;
      // On a phone the readout would cover the columns, so it opens under the time axis.
      tip.style.top = W < 500 ? `${chart.clientHeight}px` : "";
      tip.classList.add("on");
      liveRef.current!.textContent = `${when}: ${parts.whole} ${exact(value)}, ${parts.first} ${exact(first)}, ${parts.rest} ${exact(value - first)}, ${int(arbs)} arbs`;
    };

    const draw = () => {
      const W = chart.clientWidth;
      if (!W) return;
      const wide = W >= 700;
      const L = 48;
      const R = 4;
      const top = 26;
      const ht = W >= 440 ? 220 : 160;
      const base = top + ht;
      const H = base + 28;
      const pw = W - L - R;
      shown = group(cols, Math.floor(pw / MIN_SLOT));
      const n = shown.length;
      const slot = pw / n;
      const [max, step] = nice(Math.max(...shown.map((c) => c[3])));
      const y = (v: number) => base - (v / max) * ht;

      chart.querySelector("svg")?.remove();
      const svg = el("svg", { viewBox: `0 0 ${W} ${H}`, height: H, "aria-hidden": "true" });
      chart.prepend(svg);
      // The median: a gap in the retained history makes one column span hours.
      const each = median(shown.map((c) => (Date.parse(c[1]) - Date.parse(c[0])) / 1000))!;
      el("text", { x: wide ? L : 0, y: 12 }, svg, `USD per column, about ${span(each)} each`);
      for (let v = 0; v <= max + step / 2; v += step) {
        el("line", { x1: L, x2: W - R, y1: y(v), y2: y(v), stroke: v === 0 ? "var(--rule-strong)" : "var(--rule)" }, svg);
        el("text", { x: L - 8, y: y(v) + 4, "text-anchor": "end" }, svg, v === 0 ? "$0" : money(v).replace(/(\.\d*?)0+(?=\D*$)/, "$1").replace(/\.(?=\D*$)/, ""));
      }
      const hi = el("rect", { x: 0, y: top, width: slot, height: ht, fill: "var(--veil)", visibility: "hidden" }, svg);
      geo = { W, L, slot, hi };

      const bw = slot - Math.min(2, slot * 0.25);
      const bar = (i: number, y0: number, y1: number, fill: string, rounded: boolean) => {
        const r = rounded ? Math.min(3, bw / 2, y0 - y1) : 0;
        if (y0 > y1) el("path", { d: `M${L + i * slot + (slot - bw) / 2} ${y0}V${y1 + r}q0 ${-r} ${r} ${-r}h${bw - 2 * r}q${r} 0 ${r} ${r}V${y0}z`, fill }, svg);
      };
      shown.forEach(([, , , value, first], i) => {
        const split = y(first);
        const end = y(value);
        // A plate-coloured pixel between the two parts, where both have the room for it.
        const gap = split - end > 2 && base - split > 2 ? 1 : 0;
        bar(i, base, split, parts.colors[0], split - end < 0.5);
        bar(i, split - gap, end, parts.colors[1], true);
      });

      // Time ticks on round UTC hours, placed inside the column that holds them.
      const t0 = Date.parse(shown[0][0]);
      const t1 = Date.parse(shown[n - 1][1]);
      const every = STEPS.find((s) => (t1 - t0) / s <= pw / (wide ? 90 : 66)) ?? STEPS[STEPS.length - 1];
      for (let ms = Math.ceil(t0 / every) * every; ms <= t1; ms += every) {
        const i = shown.findIndex((c) => ms < Date.parse(c[1]));
        if (i < 0) break;
        const a = Date.parse(shown[i][0]);
        const x = L + (i + (ms - a) / (Date.parse(shown[i][1]) - a)) * slot;
        el("line", { x1: x, x2: x, y1: base, y2: base + 5, stroke: "var(--rule-strong)" }, svg);
        if (x < L + 16 || x > W - 20) continue;
        el("text", { x, y: base + 20, "text-anchor": "middle" }, svg, ms % 86400e3 === 0 ? dayTime(ms).split(",")[0] : hm(ms));
      }

      const hit = el("rect", { x: L, y: 0, width: pw, height: H, fill: "transparent" }, svg);
      const on = (e: MouseEvent) => {
        const i = Math.floor((e.clientX - svg.getBoundingClientRect().left - L) / slot);
        if (i >= 0 && i < n && i !== sel) show(i);
      };
      onPoint(hit, on);
      hit.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && hide());
      hide();
    };

    const onKey = (e: KeyboardEvent) => {
      const last = shown.length - 1;
      if (e.key === "Escape") return hide();
      const to = { ArrowRight: Math.min(last, sel + 1), ArrowLeft: sel < 0 ? last : Math.max(0, sel - 1), Home: 0, End: last }[e.key];
      if (to == null) return;
      e.preventDefault();
      show(to);
    };
    chart.addEventListener("keydown", onKey);
    chart.addEventListener("blur", hide);
    const stop = onWidth(chart, draw);
    return () => {
      stop();
      chart.removeEventListener("keydown", onKey);
      chart.removeEventListener("blur", hide);
    };
  }, [cols, parts]);

  return (
    <>
      <div className="chart" ref={host} tabIndex={0} role="group" aria-label={`${parts.whole} over time`} aria-describedby={help}>
        <div className="tip" ref={tipRef} aria-hidden="true" />
      </div>
      <p className="sr-only" role="status" ref={liveRef} />
      <div className="panel-foot">
        <p id={help}>Hover, tap or use the left and right arrow keys for a column&rsquo;s figures.</p>
      </div>
    </>
  );
}
