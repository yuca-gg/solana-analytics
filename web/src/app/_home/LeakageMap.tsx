"use client";

import { useRouter } from "next/navigation";
import { useEffect, useRef } from "react";
import { BAND_NAMES, bandVar, el, h, logoNode, onWidth } from "@/components/svg";
import { exact, floorTxt, int, leak, money, sameNameText, shortKey } from "@/format";
import { EDGES, type MapTok, bandOf } from "@/lib/atlas";
import { LANDED, type Landed } from "@/lib/feed";

// The map: leakage against volume, both log, the zero-arb tokens in a strip below. Hover snaps to the
// nearest dot; a click (or a second tap) opens its token page. The landmark labels are links. An arb that
// lands in the feed beside it rings its token's dot.

interface Pt {
  m: string;
  v: number;
  a: number;
  n: number;
  s: number;
  l: number;
  b: number;
  name?: string;
  symbol?: string;
  /// Set on a mint with the name of a listed coin: how many wallets hold it, or null when that is not known.
  copyHolders?: number | null;
}

/// Across: from the window's volume floor to the next decade above the largest token. Up: a fixed
/// low end, the top fits the leakiest.
const Y0 = Math.log10(4e-6);
const decade = (p: number) => (p >= 9 ? `$${10 ** (p - 9)}B` : p >= 6 ? `$${10 ** (p - 6)}M` : p >= 3 ? `$${10 ** (p - 3)}K` : `$${10 ** p}`);
/// A stable spread for the zero-arb strip, from the mint (FNV-1a).
function jitter(m: string) {
  let x = 2166136261;
  for (let i = 0; i < m.length; i++) {
    x ^= m.charCodeAt(i);
    x = Math.imul(x, 16777619);
  }
  return ((x >>> 0) % 1000) / 1000;
}

export interface MapProps {
  pts: MapTok[];
  /// Logo URLs, only for the tokens the page names: the rest get a monogram.
  logos: Record<string, string | null>;
  floor: number;
  bands: number[];
  zero: number;
  /// Landmarks to label: the three leakiest, the four most taken from, the three largest.
  leaky: string[];
  taken: string[];
  largest: string[];
  /// Mints with a token page, or null when every mint has one.
  pages: string[] | null;
  /// The window's query string, kept in token links.
  wq: string;
}

export function LeakageMap(props: MapProps) {
  const host = useRef<HTMLDivElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const legendRef = useRef<HTMLUListElement>(null);
  const ringsRef = useRef<HTMLDivElement>(null);
  const router = useRouter();

  useEffect(() => {
    const chart = host.current!;
    const tip = tipRef.current!;
    const ln = legendRef.current!;
    const rings = ringsRef.current!;
    const { logos, floor, bands, zero, pages, wq } = props;
    const pageSet = pages && new Set(pages);
    const href = (m: string) => (pageSet && !pageSet.has(m) ? null : `/token/${m}${wq}`);
    const T: Pt[] = props.pts.map(([m, v, a, n, s, name, symbol, copyHolders]) => {
      const l = v > 0 ? (a / v) * 1000 : 0;
      return { m, v, a, n, s, l, b: a > 0 ? bandOf(l) : -1, name, symbol, copyHolders };
    });
    const byMint = new Map(T.map((t) => [t.m, t]));
    const label = (t: Pt) => t.name || shortKey(t.m);
    let geo = { W: 0, H: 0 };
    /// Where each token's dot is, for the rings.
    let spots = new Map<string, { cx: number; cy: number }>();
    let hiEl: SVGCircleElement | null = null;
    let cleanup: (() => void) | null = null;

    function show(p: { t: Pt; cx: number; cy: number }) {
      const t = p.t;
      hiEl?.setAttribute("cx", String(p.cx));
      hiEl?.setAttribute("cy", String(p.cy));
      hiEl?.setAttribute("visibility", "visible");
      const sub = h("div", { className: "tip-sub" }, t.symbol ? `${t.symbol} · ` : null, h("span", { className: "mono", textContent: shortKey(t.m) }));
      const dl = h("dl", null);
      for (const [k, v] of [
        ["Arb value", exact(t.a)],
        ["Non-wash volume", money(t.v)],
        ["Arbs", int(t.n)],
        ["Searchers", int(t.s)],
      ])
        dl.append(h("dt", { textContent: k }), h("dd", { textContent: v }));
      tip.replaceChildren(
        h("div", { className: "tip-id" }, logoNode(logos[t.m] ?? null, t.symbol ?? null, t.m, t.b), h("div", { className: "tip-name", textContent: label(t) }), sub),
        h(
          "div",
          { className: "tip-lk" },
          h("b", { textContent: t.a > 0 ? leak(t.l) : "$0" }),
          h("span", { textContent: t.a > 0 ? `per $1,000 traded, ${BAND_NAMES[t.b].toLowerCase()}` : "no arbitrage recorded" }),
        ),
        dl,
      );
      if (t.copyHolders !== undefined) tip.querySelector(".tip-id")!.append(h("div", null, h("span", { className: "tok-copy", textContent: sameNameText(t.copyHolders) })));
      if (href(t.m)) tip.append(h("p", { className: "go", textContent: "Select to open the token page" }));
      const tw = 272;
      const th = tip.offsetHeight || 200;
      let lx = p.cx + 18;
      if (lx + tw > geo.W) lx = p.cx - 18 - tw;
      // With no room beside the dot it opens under it, or over it: never on it.
      const y = lx >= 0 ? p.cy - th / 2 : p.cy + 16 + th <= geo.H ? p.cy + 16 : p.cy - 16 - th;
      const ly = Math.max(0, Math.min(geo.H - th, y));
      tip.style.left = `${Math.max(0, lx)}px`;
      tip.style.top = `${ly}px`;
      tip.classList.add("on");
    }
    function hide() {
      tip.classList.remove("on");
      hiEl?.setAttribute("visibility", "hidden");
    }

    function draw() {
      cleanup?.();
      cleanup = null;
      if (!T.length || !chart.clientWidth) return;
      const X0 = Math.log10(floor);
      const X1 = Math.max(Math.ceil(X0) + 2, Math.ceil(Math.log10(Math.max(...T.map((t) => t.v)))));
      const Y1 = Math.max(2, Math.ceil(Math.log10(Math.max(...T.map((t) => t.l)))));
      const W = chart.clientWidth;
      const wide = W >= 600;
      // The strata legend takes a gutter beside the plot, or goes under it.
      const gutter = W >= 820;
      const L = gutter ? 196 : wide ? 64 : 52;
      const R = 18;
      const top = 34;
      const plotH = wide ? 500 : 380;
      const gap = 16;
      const zeroH = wide ? 60 : 48;
      const axH = 46;
      const H = top + plotH + gap + zeroH + axH;
      const pw = W - L - R;
      const x = (v: number) => L + ((Math.log10(v) - X0) / (X1 - X0)) * pw;
      const y = (l: number) => top + ((Y1 - Math.log10(l)) / (Y1 - Y0)) * plotH;
      const zy0 = top + plotH + gap;
      geo = { W, H };

      chart.querySelector("svg")?.remove();
      const svg = el("svg", { viewBox: `0 0 ${W} ${H}`, height: H, role: "group", "aria-label": "Leakage against non-wash volume, one dot per token" });
      chart.prepend(svg);

      // Strata legend in the gutter; the plot itself stays neutral so the colour lives on the dots only.
      const g0 = el("g", { "aria-hidden": "true" }, svg);
      if (gutter)
        for (let b = 0; b < 5; b++) {
          const lo = b === 0 ? 10 ** Y0 : EDGES[b - 1];
          const hi = b === 4 ? 10 ** Y1 : EDGES[b];
          const cy = (y(hi) + y(lo)) / 2;
          el("rect", { x: 0, y: cy - 15, width: 12, height: 10, fill: bandVar(b), rx: 1 }, g0);
          el("text", { x: 20, y: cy - 6, class: "band-name" }, g0, BAND_NAMES[b]);
          el("text", { x: 20, y: cy + 10, class: "band-count" }, g0, `${int(bands[b])} token${bands[b] === 1 ? "" : "s"}`);
        }
      el("rect", { x: L, y: zy0, width: pw, height: zeroH, fill: "var(--veil-faint)" }, g0);
      if (gutter) {
        el("rect", { x: 0, y: zy0 + zeroH / 2 - 15, width: 12, height: 10, fill: "var(--s0)", rx: 1 }, g0);
        el("text", { x: 20, y: zeroH / 2 + zy0 - 6, class: "band-name" }, g0, "No arb recorded");
        el("text", { x: 20, y: zeroH / 2 + zy0 + 10, class: "band-count" }, g0, `${int(zero)} token${zero === 1 ? "" : "s"}`);
      } else el("text", { x: L - 8, y: zy0 + zeroH / 2 + 4, class: "ax", "text-anchor": "end" }, g0, "None");

      // Grid and axes: solid hairlines at each decade; the four stratum boundaries one step stronger.
      const g1 = el("g", { "aria-hidden": "true" }, svg);
      for (let p = Math.ceil(Y0); p <= Y1; p++) {
        const yy = y(10 ** p);
        const edge = EDGES.some((e) => Math.abs(Math.log10(e) - p) < 1e-9);
        el("line", { x1: L, x2: L + pw, y1: yy, y2: yy, stroke: edge ? "var(--rule-strong)" : "var(--rule)", "stroke-width": 1 }, g1);
        if (wide || p % 2 === 0) {
          const v = 10 ** p;
          el("text", { x: L - 8, y: yy + 4, class: "ax", "text-anchor": "end" }, g1, v >= 1 ? `$${int(v)}` : `$${v.toFixed(-p)}`);
        }
      }
      // The floor is the left edge; decades follow, unlabelled where one would crowd the floor's label.
      el("line", { x1: L, x2: L, y1: top, y2: zy0 + zeroH, stroke: "var(--rule)", "stroke-width": 1 }, g1);
      el("text", { x: L, y: zy0 + zeroH + 20, class: "ax", "text-anchor": "start" }, g1, wide ? `${floorTxt(floor)} floor` : floorTxt(floor));
      for (let p = Math.ceil(X0 + 1e-9); p <= X1; p++) {
        const xx = x(10 ** p);
        el("line", { x1: xx, x2: xx, y1: top, y2: zy0 + zeroH, stroke: "var(--rule)", "stroke-width": 1, "stroke-opacity": 0.6 }, g1);
        if (p - X0 < (wide ? 0.3 : 0.6)) continue;
        el("text", { x: xx, y: zy0 + zeroH + 20, class: "ax", "text-anchor": p === X1 ? "end" : "middle" }, g1, decade(p));
      }
      el("text", { x: L, y: 14, class: "ttl" }, g1, wide ? "Leakage: USD taken per $1,000 traded" : "USD taken per $1,000 traded");
      el("text", { x: L + pw, y: zy0 + zeroH + 40, class: "ttl", "text-anchor": "end" }, g1, "Non-wash volume in the window");

      // Dots. Zero-arb tokens jittered inside their strip (their height carries no value), small and
      // half-transparent so the strip reads as density; the rest by band, highest drawn last, each with
      // a 1px plate ring.
      const g2 = el("g", { class: "dots", "aria-hidden": "true" }, svg);
      const pts: { t: Pt; cx: number; cy: number }[] = [];
      const zr = wide ? 1.4 : 1.2;
      const r = wide ? 4.4 : 3.2;
      for (const t of T) {
        if (t.b >= 0) continue;
        const cx = x(t.v);
        const cy = zy0 + 6 + jitter(t.m) * (zeroH - 12);
        el("circle", { cx, cy, r: zr, fill: "var(--s0)", "fill-opacity": 0.5 }, g2);
        pts.push({ t, cx, cy });
      }
      const arbed = T.filter((t) => t.b >= 0).sort((a, b) => a.l - b.l);
      for (const t of arbed) {
        const cx = x(t.v);
        const cy = y(Math.max(t.l, 10 ** Y0));
        el("circle", { cx, cy, r, fill: bandVar(t.b), stroke: "var(--plate)", "stroke-width": 1 }, g2);
        pts.push({ t, cx, cy });
      }

      spots = new Map(pts.map((p) => [p.t.m, p]));
      rings.replaceChildren();

      // Landmarks: the leakiest, the most taken from, the largest by volume. Each label is measured
      // as rendered and placed where it clears the plot's edges, every landmark dot and every label before it.
      const pick: Pt[] = [];
      const seen = new Set<string>();
      for (const m of [...props.leaky.slice(0, 3), ...props.taken.slice(0, 4), ...props.largest.slice(0, wide ? 3 : 1)]) {
        const t = byMint.get(m);
        if (t?.name && !seen.has(label(t))) {
          seen.add(label(t));
          pick.push(t);
        }
      }
      const boxes: [number, number, number, number][] = [];
      const marks = pick.map((t) => pts.find((q) => q.t === t)!);
      const g3 = el("g", {}, svg);
      const PAD = 3;
      for (const t of pick) {
        const p = pts.find((q) => q.t === t)!;
        const txt = label(t);
        const link = href(t.m);
        const a = link ? el("a", { href: link, class: "note", "aria-label": `${txt}: ${leak(t.l)} per $1,000, ${money(t.a)} taken. Open token page` }, g3) : el("g", { class: "note" }, g3);
        const text = el("text", { x: 0, y: 0 }, a, txt);
        const w = text.getComputedTextLength() + 6;
        const hh = 16;
        const cands: [number, number, "start" | "end" | "middle"][] = [
          [p.cx + 9, p.cy - 8, "start"],
          [p.cx - 9 - w, p.cy - 8, "end"],
          [p.cx - w / 2, p.cy - 24, "middle"],
          [p.cx - w / 2, p.cy + 8, "middle"],
        ];
        const fit = cands.find(
          ([bx, by]) =>
            bx >= L &&
            bx + w <= L + pw &&
            by >= top &&
            by + hh <= top + plotH &&
            !boxes.some((o) => bx < o[0] + o[2] + PAD && bx + w + PAD > o[0] && by < o[1] + o[3] + PAD && by + hh + PAD > o[1]) &&
            !marks.some((q) => q.cx + r + 2 > bx - PAD && q.cx - r - 2 < bx + w + PAD && q.cy + r + 2 > by && q.cy - r - 2 < by + hh),
        );
        if (!fit) {
          a.remove();
          continue;
        }
        boxes.push([fit[0], fit[1], w, hh]);
        a.prepend(el("circle", { cx: p.cx, cy: p.cy, r: r + 2, fill: bandVar(t.b), stroke: "var(--ink)", "stroke-width": 1.5 }));
        text.setAttribute("x", String(fit[2] === "start" ? fit[0] + 2 : fit[2] === "end" ? fit[0] + w - 2 : fit[0] + w / 2));
        text.setAttribute("y", String(fit[1] + 12));
        text.setAttribute("text-anchor", fit[2]);
        // Not on a tap: the readout would come between the finger and the link.
        a.addEventListener("focus", () => a.matches(":focus-visible") && show(p));
        a.addEventListener("blur", hide);
        a.addEventListener("pointerenter", (e) => (e as PointerEvent).pointerType !== "touch" && show(p));
        a.addEventListener("pointerleave", (e) => (e as PointerEvent).pointerType !== "touch" && hide());
        if (link)
          a.addEventListener("click", (e) => {
            e.preventDefault();
            router.push(link);
          });
      }

      hiEl = el("circle", { r: r + 3, fill: "none", stroke: "var(--ink)", "stroke-width": 2, visibility: "hidden", "pointer-events": "none" }, svg);
      const hit = el("rect", { x: L, y: top, width: pw, height: zy0 + zeroH - top, fill: "transparent", class: "hit" });
      svg.insertBefore(hit, g3);
      let cur: (typeof pts)[number] | null = null;
      let touch = false;
      const nearest = (e: MouseEvent) => {
        const bb = svg.getBoundingClientRect();
        const mx = e.clientX - bb.left;
        const my = e.clientY - bb.top;
        let best = null;
        let bd = 24 * 24;
        for (const p of pts) {
          const d = (p.cx - mx) ** 2 + (p.cy - my) ** 2;
          if (d < bd) {
            bd = d;
            best = p;
          }
        }
        return best;
      };
      hit.addEventListener("pointermove", (e) => {
        if (e.pointerType === "touch") return;
        const best = nearest(e);
        hit.classList.toggle("on", !!best && !!href(best.t.m));
        if (best !== cur) {
          cur = best;
          if (best) show(best);
          else hide();
        }
      });
      hit.addEventListener("pointerleave", (e) => {
        if (e.pointerType !== "touch") {
          cur = null;
          hide();
        }
      });
      // Touch has no hover: the first tap on a dot shows its figures, a second tap on the same dot opens it.
      // It waits for the click, so a finger that scrolls the page over the map shows nothing.
      hit.addEventListener("pointerdown", (e) => {
        touch = e.pointerType === "touch";
      });
      const open = () => {
        const link = cur && href(cur.t.m);
        if (link) router.push(link);
      };
      hit.addEventListener("click", (e) => {
        const best = touch ? nearest(e) : cur;
        if (best === cur) return open();
        cur = best;
        if (best) show(best);
        else hide();
      });
      tip.onclick = open;

      ln.classList.toggle("on", !gutter);
      ln.replaceChildren();
      if (!gutter) {
        const items: [string, number, string][] = [...BAND_NAMES.map((n, b): [string, number, string] => [n, bands[b], bandVar(b)]).reverse(), ["No arb recorded", zero, "var(--s0)"]];
        for (const [n, c, col] of items) {
          const i = h("i", null);
          i.style.background = col;
          ln.append(h("li", null, i, `${n} `, h("span", { textContent: int(c) })));
        }
      }
      cleanup = () => hide();
    }

    // The rings are HTML over the plot, each on its own layer: an animation inside the SVG would paint
    // its thousands of dots again on every frame.
    const reduced = matchMedia("(prefers-reduced-motion: reduce)");
    const onLanded = (e: Event) => {
      const { mint, usd } = (e as CustomEvent<Landed>).detail;
      const p = spots.get(mint);
      if (!p) return;
      const size = usd >= 10 ? 96 : usd >= 1 ? 60 : 32;
      const ring = h("i", { className: usd >= 1 ? "big" : "" });
      ring.style.cssText = `left:${p.cx - size / 2}px;top:${p.cy - size / 2}px;width:${size}px;height:${size}px`;
      rings.append(ring);
      if (reduced.matches) setTimeout(() => ring.remove(), 1200);
      else
        ring.animate(
          [
            { transform: "scale(0.2)", opacity: 1 },
            { transform: "scale(1)", opacity: 0 },
          ],
          { duration: usd >= 10 ? 1600 : usd >= 1 ? 1200 : 800, easing: "cubic-bezier(0.16, 1, 0.3, 1)" },
        ).onfinish = () => ring.remove();
    };
    addEventListener(LANDED, onLanded);

    hide();
    const stop = onWidth(chart, draw);
    // Labels are measured in the page font: draw again once it has loaded.
    let live = true;
    document.fonts.ready.then(() => live && draw());
    return () => {
      live = false;
      stop();
      removeEventListener(LANDED, onLanded);
    };
  }, [props, router]);

  return (
    <>
      <div className="chart" ref={host}>
        <div className="rings" ref={ringsRef} aria-hidden="true" />
        <div className="tip" ref={tipRef} aria-hidden="true" />
      </div>
      <ul className="legend-narrow" ref={legendRef} aria-label="Leakage classes" />
    </>
  );
}
