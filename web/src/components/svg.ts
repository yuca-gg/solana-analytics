// Small helpers the charts share. The charts draw SVG imperatively: they measure their box and the
// labels' text before placing anything, which declarative rendering cannot do in one pass.

const NS = "http://www.w3.org/2000/svg";

/// An SVG element with `attrs`, appended to `parent`, with `text` as its content when given.
export function el<K extends keyof SVGElementTagNameMap>(name: K, attrs: Record<string, string | number>, parent?: Element | null, text?: string): SVGElementTagNameMap[K] {
  const e = document.createElementNS(NS, name);
  for (const k in attrs) e.setAttribute(k, String(attrs[k]));
  if (text != null) e.textContent = text;
  parent?.append(e);
  return e;
}

/// An HTML element with properties and children, for tooltips the charts fill.
export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> | null, ...kids: (Node | string | null | false)[]): HTMLElementTagNameMap[K] {
  const e = Object.assign(document.createElement(tag), props ?? {});
  e.append(...kids.filter((k): k is Node | string => k != null && k !== false));
  return e;
}

/// The colour of a leakage stratum (0 to 4), or of "no arb recorded" (-1).
export const bandVar = (b: number) => `var(--s${b + 1})`;

export const BAND_NAMES = ["Under $0.01", "$0.01 to $0.10", "$0.10 to $1", "$1 to $10", "$10 and up"];

/// Calls `draw` now and whenever the element's width changes.
export function onWidth(node: Element, draw: () => void): () => void {
  let w = -1;
  const ro = new ResizeObserver(() => {
    if (node.clientWidth !== w) {
      w = node.clientWidth;
      draw();
    }
  });
  ro.observe(node);
  return () => ro.disconnect();
}

/// Calls `on` for a hover, a tap, or a finger drawn sideways. A finger moving up or down scrolls the
/// page and picks nothing on its way.
export function onPoint(node: SVGElement, on: (e: MouseEvent) => void) {
  let from = { x: 0, y: 0 };
  node.addEventListener("pointerdown", (e) => (from = { x: e.clientX, y: e.clientY }));
  node.addEventListener("pointermove", (e) => (e.pointerType !== "touch" || Math.abs(e.clientX - from.x) > Math.abs(e.clientY - from.y)) && on(e));
  node.addEventListener("click", on);
}

/// A token's logo for a tooltip: its CoinGecko image, or a monogram ringed in its stratum colour.
export function logoNode(image: string | null, symbol: string | null, mint: string, band: number, size = 32): HTMLElement {
  const mono = () => {
    const d = h("span", { className: "logo mono-mark", textContent: (symbol || mint).slice(0, 1).toUpperCase() });
    d.setAttribute("aria-hidden", "true");
    d.style.width = d.style.height = `${size}px`;
    d.style.borderColor = bandVar(band);
    return d;
  };
  if (!image) return mono();
  const im = h("img", { className: "logo", width: size, height: size, alt: "", decoding: "async", referrerPolicy: "no-referrer", src: image });
  im.addEventListener("error", () => im.replaceWith(mono()), { once: true });
  return im;
}
