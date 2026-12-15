"use client";

import { useEffect, useId, useRef } from "react";
import { el, h, onPoint, onWidth } from "@/components/svg";
import { exact, int, money } from "@/format";

// Every ranked leader as a dot: leader slots against arb value per 1,000 of them, both on log scales,
// with the rate over all leaders as a line. Hover, tap or the arrow keys read a leader.

export type Dot = [name: string, slots: number, value: number, rate: number];

/// Powers of ten, and their halves and fifths when there are few of them, inside a range.
function ticks(lo: number, hi: number): number[] {
  const tens = Math.log10(hi / lo);
  const out: number[] = [];
  for (let p = Math.floor(Math.log10(lo)); p <= Math.ceil(Math.log10(hi)); p++) for (const k of tens < 1 ? [1, 2, 3, 5] : tens < 2.5 ? [1, 3] : [1]) out.push(k * 10 ** p);
  return out.filter((t) => t >= lo && t <= hi);
}

export function RateChart({ dots, rate }: { dots: Dot[]; rate: number }) {
  const help = useId();
  const host = useRef<HTMLDivElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const liveRef = useRef<HTMLParagraphElement>(null);

  useEffect(() => {
    const chart = host.current!;
    const tip = tipRef.current!;
    // Left to right, as the arrow keys walk them.
    const order = [...dots].sort((a, b) => a[1] - b[1]);
    let sel = -1;
    let at: [number, number][] = [];
    let mark: SVGCircleElement | null = null;

    const hide = () => {
      sel = -1;
      tip.classList.remove("on");
      mark?.setAttribute("visibility", "hidden");
    };
    const show = (i: number) => {
      sel = i;
      const [name, slots, value, r] = order[i];
      const [x, y] = at[i];
      mark?.setAttribute("cx", String(x));
      mark?.setAttribute("cy", String(y));
      mark?.setAttribute("visibility", "visible");
      const dl = h("dl", null);
      for (const [k, v] of [
        ["Per 1,000 slots", exact(r)],
        ["Leader slots", int(slots)],
        ["Arb value", exact(value)],
      ])
        dl.append(h("dt", { textContent: k }), h("dd", { textContent: v }));
      tip.replaceChildren(h("p", { className: "tip-name", textContent: name, dir: "auto" }), dl);
      const w = tip.offsetWidth;
      tip.style.left = `${Math.max(0, x + 14 + w > chart.clientWidth ? x - 14 - w : x + 14)}px`;
      tip.style.top = `${Math.max(0, Math.min(chart.clientHeight - tip.offsetHeight, y - 20))}px`;
      tip.classList.add("on");
      liveRef.current!.textContent = `${name}: ${exact(r)} per 1,000 leader slots, ${int(slots)} slots, ${exact(value)} arb value`;
    };

    const draw = () => {
      const W = chart.clientWidth;
      if (!W || !order.length) return;
      const [L, R, top, ht] = [56, 10, 26, 280];
      const base = top + ht;
      const H = base + 44;
      const rates = order.map((d) => d[3]).filter((r) => r > 0);
      const [x0, x1] = [order[0][1] * 0.92, order[order.length - 1][1] * 1.08];
      const [y0, y1] = [Math.min(rate, ...rates) * 0.8, Math.max(rate, ...rates) * 1.25];
      const x = (v: number) => L + (Math.log(v / x0) / Math.log(x1 / x0)) * (W - L - R);
      // A rate of zero has no place on a log scale: it sits on the axis.
      const y = (v: number) => (v > 0 ? base - (Math.log(v / y0) / Math.log(y1 / y0)) * ht : base);

      chart.querySelector("svg")?.remove();
      const svg = el("svg", { viewBox: `0 0 ${W} ${H}`, height: H, "aria-hidden": "true" });
      chart.prepend(svg);
      el("text", { x: 0, y: 12 }, svg, "Arb value per 1,000 leader slots, log scale");
      el("text", { x: W - R, y: H - 4, "text-anchor": "end" }, svg, "Leader slots, log scale");
      for (const v of ticks(y0, y1)) {
        el("line", { x1: L, x2: W - R, y1: y(v), y2: y(v), stroke: "var(--rule)" }, svg);
        el("text", { x: L - 8, y: y(v) + 4, "text-anchor": "end" }, svg, v >= 1 ? `$${int(v)}` : money(v));
      }
      el("line", { x1: L, x2: W - R, y1: base, y2: base, stroke: "var(--rule-strong)" }, svg);
      for (const v of ticks(x0, x1)) {
        el("line", { x1: x(v), x2: x(v), y1: base, y2: base + 5, stroke: "var(--rule-strong)" }, svg);
        if (x(v) < W - 24) el("text", { x: x(v), y: base + 20, "text-anchor": "middle" }, svg, int(v));
      }
      at = order.map((d) => [x(d[1]), y(d[3])]);
      const g = el("g", { class: "dots" }, svg);
      for (const [cx, cy] of at) el("circle", { cx, cy, r: 4 }, g);
      el("line", { x1: L, x2: W - R, y1: y(rate), y2: y(rate), stroke: "var(--ink)", "stroke-width": 1.5 }, svg);
      el("text", { x: W - R, y: y(rate) - 7, class: "ref", "text-anchor": "end" }, svg, `All leaders ${money(rate)}`);
      mark = el("circle", { r: 6, class: "on", visibility: "hidden" }, svg);

      const hit = el("rect", { x: 0, y: 0, width: W, height: H, fill: "transparent" }, svg);
      onPoint(hit, (e) => {
        const box = svg.getBoundingClientRect();
        const [px, py] = [e.clientX - box.left, e.clientY - box.top];
        const d = at.map(([cx, cy]) => Math.hypot(cx - px, cy - py));
        const i = d.indexOf(Math.min(...d));
        if (d[i] > 32) hide();
        else if (i !== sel) show(i);
      });
      hit.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && hide());
      hide();
    };

    const onKey = (e: KeyboardEvent) => {
      const last = order.length - 1;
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
  }, [dots, rate]);

  return (
    <>
      <div className="chart" ref={host} tabIndex={0} role="group" aria-label="Arb value per 1,000 leader slots against leader slots" aria-describedby={help}>
        <div className="tip" ref={tipRef} aria-hidden="true" />
      </div>
      <p className="sr-only" role="status" ref={liveRef} />
      <div className="panel-foot">
        <p id={help}>Hover, tap or use the left and right arrow keys for a leader&rsquo;s figures.</p>
      </div>
    </>
  );
}
