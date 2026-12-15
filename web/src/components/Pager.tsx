"use client";

import type { ReactNode } from "react";

const arrowL = (
  <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M13 8H3M7 4 3 8l4 4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);
const arrowR = (
  <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M3 8h10M9 4l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

/// First, last and the pages around the current one; phones keep Previous, the current page and Next.
/// A new page brings the top of `table` (an id) back into view.
export function Pager({ page, pages, table, to: go }: { page: number; pages: number; table: string; to: (page: number) => void }) {
  if (pages <= 1) return <nav className="pager" aria-label="Pages" hidden />;
  const to = (p: number) => {
    go(p);
    const el = document.getElementById(table);
    if (el && el.getBoundingClientRect().top < 0) el.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  };
  const show = new Set([1, pages, page - 1, page, page + 1]);
  if (page <= 3) [2, 3, 4].forEach((p) => show.add(p));
  if (page >= pages - 2) [pages - 1, pages - 2, pages - 3].forEach((p) => show.add(p));
  const items: ReactNode[] = [];
  let last = 0;
  for (const p of [...show].filter((p) => p >= 1 && p <= pages).sort((a, b) => a - b)) {
    if (p - last > 1)
      items.push(
        <span key={`gap${p}`} className="gap" aria-hidden="true">
          …
        </span>,
      );
    items.push(
      <button key={p} type="button" className="num" aria-label={`Page ${p} of ${pages}`} aria-current={p === page ? "page" : undefined} onClick={() => to(p)}>
        {p.toLocaleString("en-US")}
      </button>,
    );
    last = p;
  }
  return (
    <nav className="pager" aria-label="Pages">
      <button type="button" className="step" disabled={page <= 1} onClick={() => to(page - 1)}>
        {arrowL}
        Previous
      </button>
      {items}
      <button type="button" className="step" disabled={page >= pages} onClick={() => to(page + 1)}>
        Next
        {arrowR}
      </button>
    </nav>
  );
}
