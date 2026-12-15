"use client";

import { type CSSProperties, useEffect, useRef } from "react";
import { el, h, onPoint, onWidth } from "@/components/svg";
import { exact, int, pct2 } from "@/format";

// Per-slot rate as a dot plot, with the all-client rate as reference, and slot share against arb share
// as a dumbbell. Hover or tap a row for its figures.

/// One charted client: name, leader slots, slot share %, arb value, arb share %, USD per 1,000 slots.
export type Row = [client: string, slots: number, slotShare: number, arb: number, arbShare: number, rate: number];

const usd0 = (v: number) => `$${int(v)}`;
function nice(max: number): [number, number] {
  for (const step of [25, 50, 100, 200, 250, 500, 1000]) {
    const top = Math.ceil(max / step) * step;
    if (top / step <= 6) return [top, step];
  }
  const step = 10 ** Math.ceil(Math.log10(max / 6));
  return [Math.ceil(max / step) * step, step];
}

export function SchedulerChart({ rows, rate }: { rows: Row[]; rate: number }) {
  const host = useRef<HTMLDivElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const chart = host.current!;
    const tip = tipRef.current!;
    const n = rows.length;
    type Panel = { x: number; w: number; y: number; head: number };
    let geo: { W: number; H: number; wide: boolean; B: Panel; rowH: number; hl: SVGRectElement } | null = null;

    const hide = () => {
      tip.classList.remove("on");
      geo?.hl.setAttribute("visibility", "hidden");
    };
    const show = (r: Row, i: number, P: Panel) => {
      if (!geo) return;
      const { W, wide, rowH, hl } = geo;
      const y0 = P.y + i * rowH;
      for (const [k, v] of Object.entries({ x: -8, y: y0, width: W + 8, height: rowH })) hl.setAttribute(k, String(v));
      hl.setAttribute("visibility", "visible");
      const dl = h("dl", null);
      for (const [k, v] of [
        ["Leader slots", `${int(r[1])} (${pct2(r[2])})`],
        ["Arb value", `${exact(r[3])} (${pct2(r[4])})`],
        ["All clients", `${exact(rate)} per 1,000`],
      ])
        dl.append(h("dt", { textContent: k }), h("dd", { textContent: v }));
      tip.replaceChildren(h("div", { className: "tip-name", textContent: r[0] }), h("div", { className: "tip-lk" }, h("b", { textContent: exact(r[5]) }), h("span", { textContent: "per 1,000 leader slots" })), dl);
      const tw = 260;
      const th = tip.offsetHeight || 150;
      const lx = wide ? Math.min(W - tw, geo.B.x - 24) : Math.max(0, W - tw);
      let ly = y0 + rowH + 6;
      if (ly + th > geo.H) ly = y0 - th - 6;
      tip.style.left = `${lx}px`;
      tip.style.top = `${ly}px`;
      tip.classList.add("on");
    };

    const draw = () => {
      const W = chart.clientWidth;
      if (!W || !n) return;
      const wide = W >= 760;
      const [aMax, aStep] = nice(Math.max(...rows.map((r) => r[5]), rate));
      const sMax = Math.ceil(Math.max(...rows.flatMap((r) => [r[2], r[4]])) / 10) * 10;
      const R = 16;
      let A: Panel;
      let B: Panel;
      let H: number;
      let rowH: number;
      if (wide) {
        const Lw = 196;
        const gap = 72;
        const top = 64;
        rowH = 40;
        const pw = W - Lw - R - gap;
        A = { x: Lw, w: Math.round(pw * 0.56), y: top, head: 0 };
        B = { x: Lw + A.w + gap, w: pw - A.w, y: top, head: 0 };
        H = top + n * rowH + 40;
      } else {
        rowH = 52;
        A = { x: 0, w: W - R - 40, y: 68, head: 0 };
        const aH = 68 + n * rowH + 36;
        B = { x: 0, w: W - R - 4, y: aH + 72, head: aH + 16 };
        H = B.y + n * rowH + 36;
      }
      const xa = (v: number) => A.x + (v / aMax) * A.w;
      const xb = (v: number) => B.x + (v / sMax) * B.w;
      // On phones the client's name sits above its track.
      const yc = (P: Panel, i: number) => P.y + i * rowH + (wide ? rowH / 2 : 34);

      chart.querySelector("svg")?.remove();
      const svg = el("svg", { viewBox: `0 0 ${W} ${H}`, height: H, role: "img", "aria-label": "Arb value per 1,000 leader slots by client, and its share of slots and of arb value", "aria-describedby": "sched-cap" });
      chart.prepend(svg);
      const hl = el("rect", { class: "hl", visibility: "hidden" }, svg);
      geo = { W, H, wide, B, rowH, hl };

      const g0 = el("g", {}, svg);
      el("text", { x: A.x, y: A.head + 14, class: "ttl" }, g0, "USD per 1,000 leader slots");
      el("text", { x: A.x, y: A.head + 32, class: "sub" }, g0, "Long-tail arb value in the client’s blocks");
      el("text", { x: B.x, y: B.head + 14, class: "ttl" }, g0, "Share of the window, %");
      const ky = B.head + 32;
      el("circle", { cx: B.x + 5, cy: ky - 4, r: 4.5, fill: "var(--plate)", stroke: "var(--ink-2)", "stroke-width": 2 }, g0);
      el("text", { x: B.x + 16, y: ky, class: "sub" }, g0, "Leader slots");
      el("circle", { cx: B.x + 112, cy: ky - 4, r: 5, fill: "var(--ink)" }, g0);
      el("text", { x: B.x + 123, y: ky, class: "sub" }, g0, "Arb value");

      const g1 = el("g", {}, svg);
      const axis = (P: Panel, max: number, step: number, x: (v: number) => number, f: (v: number) => string) => {
        const y1 = P.y + n * rowH;
        for (let v = 0; v <= max + 1e-9; v += step) {
          el("line", { x1: x(v), x2: x(v), y1: P.y, y2: y1, stroke: "var(--rule)", "stroke-width": 1 }, g1);
          // Phones label every other tick so the figures never touch.
          if (wide || Math.round(v / step) % 2 === 0) el("text", { x: x(v), y: y1 + 18, class: "ax", "text-anchor": v === 0 ? "start" : v >= max ? "end" : "middle" }, g1, f(v));
        }
      };
      axis(A, aMax, aStep, xa, usd0);
      axis(B, sMax, 10, xb, (v) => `${v}%`);

      const g2 = el("g", {}, svg);
      const label = (P: Panel, r: Row, i: number) => {
        const y = wide ? yc(P, i) : P.y + i * rowH + 14;
        el("text", { x: wide ? 0 : P.x, y: wide ? y - 2 : y, class: "cl" }, g2, r[0]);
        el("text", wide ? { x: 0, y: y + 14, class: "cl-n" } : { x: P.x + W - R, y, class: "cl-n", "text-anchor": "end" }, g2, `${int(r[1])} slots`);
      };
      rows.forEach((r, i) => {
        label(A, r, i);
        if (!wide) label(B, r, i);
      });

      const rx = xa(rate);
      el("line", { x1: rx, x2: rx, y1: A.y - 20, y2: A.y + n * rowH, stroke: "var(--ink-muted)", "stroke-width": 1.5 }, g1);
      el("text", { x: rx + 6, y: A.y - 8, class: "ref" }, g1, `All clients ${usd0(rate)}`);

      const g3 = el("g", { class: "marks" }, svg);
      rows.forEach((r, i) => {
        const ya = yc(A, i);
        const yb = yc(B, i);
        el("line", { x1: A.x, x2: xa(r[5]), y1: ya, y2: ya, stroke: "var(--rule-strong)", "stroke-width": 2, "stroke-linecap": "round" }, g3);
        el("circle", { cx: xa(r[5]), cy: ya, r: 5.5, fill: "var(--ink)", stroke: "var(--plate)", "stroke-width": 2 }, g3);
        el("text", { x: xa(r[5]) + 11, y: ya + 4, class: "val" }, g3, usd0(r[5]));
        const s1 = xb(r[2]);
        const s2 = xb(r[4]);
        el("line", { x1: s1, x2: s2, y1: yb, y2: yb, stroke: "var(--ink-muted)", "stroke-width": 2 }, g3);
        el("circle", { cx: s1, cy: yb, r: 4.5, fill: "var(--plate)", stroke: "var(--ink-2)", "stroke-width": 2 }, g3);
        el("circle", { cx: s2, cy: yb, r: 5.5, fill: "var(--ink)", stroke: "var(--plate)", "stroke-width": 2 }, g3);
      });

      // The whole row is the target, in both panels.
      const hit = el("rect", { x: 0, y: 0, width: W, height: H, fill: "transparent" }, svg);
      const rowAt = (e: MouseEvent): [number, Panel] | null => {
        const my = e.clientY - svg.getBoundingClientRect().top;
        for (const P of wide ? [A] : [A, B]) {
          const i = Math.floor((my - P.y) / rowH);
          if (i >= 0 && i < n) return [i, P];
        }
        return null;
      };
      const on = (e: MouseEvent) => {
        const at = rowAt(e);
        if (at) show(rows[at[0]], at[0], at[1]);
        else hide();
      };
      onPoint(hit, on);
      hit.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && hide());
    };
    hide();
    return onWidth(chart, draw);
  }, [rows, rate]);

  return (
    <div className="chart" ref={host} style={{ "--n": rows.length } as CSSProperties}>
      <div className="tip" ref={tipRef} aria-hidden="true" />
    </div>
  );
}
