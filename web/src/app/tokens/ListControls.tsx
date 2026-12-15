"use client";

import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { type ReactNode, useRef, useTransition } from "react";
import { Pager } from "@/components/Pager";
import { TYPE_NAMES, type TokenType } from "@/lib/atlas";
import { SORTS, type SortKey } from "./sorts";

// The list's own controls, all kept in the URL so a link opens the same view: the filters, the sort
// (a select on phones, the column headers on desktop) and the pager. Each change asks the server for
// the page of rows it names.

function useListUrl() {
  const router = useRouter();
  const pathname = usePathname();
  const params = useSearchParams();
  const [, start] = useTransition();
  return (change: Record<string, string | null>) =>
    start(() => {
      const q = new URLSearchParams(params);
      for (const [k, v] of Object.entries(change)) if (v == null) q.delete(k);
      else q.set(k, v);
      router.replace(q.size ? `${pathname}?${q}` : pathname, { scroll: false });
    });
}

const sortParam = (k: SortKey) => (k === "leakage_rate" ? null : k);

export function Filter({ q }: { q: string }) {
  const go = useListUrl();
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  return (
    <div className="filter">
      <label htmlFor="q">Filter by name, symbol or mint</label>
      <div className="field">
        <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
          <path d="M2 3.5h12M4.5 8h7M7 12.5h2" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
        <input
          id="q"
          type="search"
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder="e.g. BONK or 2V1V"
          defaultValue={q}
          onChange={(e) => {
            const v = e.target.value.trim();
            clearTimeout(timer.current);
            timer.current = setTimeout(() => go({ q: v || null, page: null }), 160);
          }}
        />
      </div>
    </div>
  );
}

export function TypeSelect({ type }: { type: TokenType | null }) {
  const go = useListUrl();
  return (
    <div className="pick">
      <label htmlFor="type">Type</label>
      <select id="type" value={type ?? ""} onChange={(e) => go({ type: e.target.value || null, page: null })}>
        <option value="">All types</option>
        {Object.entries(TYPE_NAMES).map(([k, label]) => (
          <option key={k} value={k}>
            {label}
          </option>
        ))}
      </select>
    </div>
  );
}

export function SortSelect({ sort }: { sort: SortKey }) {
  const go = useListUrl();
  return (
    <div className="pick sort-by">
      <label htmlFor="sort">Rank by</label>
      <select id="sort" value={sort} onChange={(e) => go({ sort: sortParam(e.target.value as SortKey), page: null })}>
        {SORTS.map(([k, label]) => (
          <option key={k} value={k}>
            {label}
          </option>
        ))}
      </select>
    </div>
  );
}

export function SortHeader({ k, label, current, className }: { k: SortKey; label: string; current: SortKey; className: string }) {
  const go = useListUrl();
  return (
    <th scope="col" className={className} aria-sort={k === current ? "descending" : undefined}>
      <button type="button" onClick={() => go({ sort: sortParam(k), page: null })}>
        {label}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M5 1.5v7M2 5.5l3 3 3-3" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
    </th>
  );
}

export function ClearFilter() {
  const go = useListUrl();
  return (
    <button
      type="button"
      className="btn"
      onClick={() => {
        const input = document.getElementById("q") as HTMLInputElement | null;
        if (input) {
          input.value = "";
          input.focus();
        }
        go({ q: null, type: null, page: null });
      }}
    >
      Clear filters
    </button>
  );
}

export function ListPager({ page, pages }: { page: number; pages: number }) {
  const go = useListUrl();
  return <Pager page={page} pages={pages} table="rows" to={(p) => go({ page: p > 1 ? String(p) : null })} />;
}

/// A table row that opens `href` on a click anywhere outside its own links, unless text is selected.
export function LinkedRow({ href, children }: { href: string | null; children: ReactNode }) {
  const router = useRouter();
  if (!href) return <tr>{children}</tr>;
  return (
    <tr className="linked" onClick={(e) => !(e.target as Element).closest("a, button") && !getSelection()?.toString() && router.push(href)}>
      {children}
    </tr>
  );
}
