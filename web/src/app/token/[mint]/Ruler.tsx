"use client";

import { useEffect, useRef } from "react";
import { bandVar, el, onWidth } from "@/components/svg";
import { leak } from "@/format";
import { EDGES } from "@/lib/atlas";

/// The strata ruler: a log scale from $0.001 to $100 per $1,000, one segment per stratum; this token
/// marked above, the window's median arbitraged token below.
export function Ruler({ l, band, label, median }: { l: number; band: number; label: string; median: number | null }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const node = host.current!;
    const draw = () => {
      node.replaceChildren();
      const w = node.clientWidth;
      if (!w) return;
      const H = 84;
      const by = 28;
      const bh = 14;
      const X0 = -3;
      const X1 = 2;
      const x = (v: number) => ((Math.log10(Math.min(Math.max(v, 10 ** X0), 10 ** X1)) - X0) / (X1 - X0)) * w;
      const svg = el("svg", {
        viewBox: `0 0 ${w} ${H}`,
        height: H,
        role: "img",
        "aria-label": `Leakage classes from under $0.01 to $10 and up per $1,000. This token: ${leak(l)}.${median != null ? ` Median arbitraged token: ${leak(median)}.` : ""}`,
      });
      const bounds = [10 ** X0, ...EDGES, 10 ** X1];
      for (let b = 0; b < 5; b++) {
        const x0 = x(bounds[b]) + (b ? 1 : 0);
        const x1 = x(bounds[b + 1]) - (b < 4 ? 1 : 0);
        el("rect", { x: x0, y: by, width: x1 - x0, height: bh, fill: bandVar(b) }, svg);
      }
      for (const e of EDGES) el("text", { x: x(e), y: by + bh + 16, class: "ax", "text-anchor": "middle" }, svg, e >= 1 ? `$${e}` : `$${e.toFixed(2)}`);
      if (median != null) {
        const mx = x(median);
        el("line", { x1: mx, x2: mx, y1: by, y2: by + bh + 4, stroke: "var(--ink-2)", "stroke-width": 1.5 }, svg);
        el("text", { x: mx, y: H - 2, class: "md", "text-anchor": mx < w * 0.25 ? "start" : mx > w * 0.75 ? "end" : "middle" }, svg, `Median arbitraged token ${leak(median)}`);
      }
      if (band >= 0) {
        const tx = x(l);
        el("path", { d: `M${tx - 6} ${by - 12} h12 l-6 8 z`, fill: "var(--ink)" }, svg);
        el("line", { x1: tx, x2: tx, y1: by - 4, y2: by + bh + 2, stroke: "var(--ink)", "stroke-width": 2 }, svg);
        const anchor = tx < w * 0.2 ? "start" : tx > w * 0.8 ? "end" : "middle";
        const off = anchor === "start" ? -6 : anchor === "end" ? 6 : 0;
        el("text", { x: tx + off, y: by - 16, class: "mk", "text-anchor": anchor }, svg, `${l < 10 ** X0 ? "Under $0.001: " : ""}${label} ${leak(l)}`);
      }
      node.append(svg);
    };
    return onWidth(node, draw);
  }, [l, band, label, median]);
  return <div className="ruler" ref={host} />;
}
