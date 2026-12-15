"use client";

import { useSearchParams } from "next/navigation";
import { useMemo, useRef } from "react";
import { CopyButton } from "@/components/CopyButton";
import { CsvButton } from "@/components/CsvButton";
import { Pager } from "@/components/Pager";
import { exact, int, pct2, shortKey } from "@/format";
import { MIN_SLOTS } from "./calc";

/// A leader as the page sends it, most arb value first: hundreds go in the page, so each is a bare
/// tuple. The share is in percent.
export type Row = [
  identity: string,
  name: string | null,
  client: string,
  city: string | null,
  country: string | null,
  stake: number | null,
  slots: number,
  arbs: number,
  value: number,
  share: number,
  rate: number,
  backrun: number,
  tips: number,
];
const CSV = ["identity", "name", "client", "city", "country", "stake_sol", "leader_slots", "arb_count", "arb_value_usd", "arb_value_share_percent", "arb_value_per_1k_slots_usd", "backrun_value_usd", "jito_tips_usd"];

const PAGE = 25;
/// The sorts by their name in the URL. A rate on too few slots is not ranked: it goes last.
const SORTS: Record<string, [label: string, key: (r: Row) => number]> = {
  value: ["Arb value", (r) => r[8]],
  rate: ["Per 1,000 slots", (r) => (r[6] >= MIN_SLOTS ? r[10] : -1)],
  backrun: ["From back-runs", (r) => r[11]],
  slots: ["Leader slots", (r) => r[6]],
  stake: ["Stake, SOL", (r) => r[5] ?? -1],
};

/// Every leader, searched, sorted and paged in the browser. Every choice lives in the URL, as on the token list.
export function ValidatorTable({ rows, file }: { rows: Row[]; file: string }) {
  const params = useSearchParams();
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const input = useRef<HTMLInputElement>(null);
  const q = params.get("q")?.trim() ?? "";
  const want = params.get("sort") ?? "";
  const sort = Object.hasOwn(SORTS, want) ? want : "value";

  // A new filter or sort starts again from the first page.
  const set = (k: "q" | "sort" | "page", v: string | null) => {
    const p = new URLSearchParams(location.search);
    p.delete("page");
    if (v) p.set(k, v);
    else p.delete(k);
    history.replaceState(null, "", location.pathname + (p.size ? `?${p}` : ""));
  };
  const search = (v: string) => set("q", v.trim() || null);
  const sortBy = (k: string) => set("sort", k === "value" ? null : k);

  const ranked = useMemo(() => {
    const key = SORTS[sort][1];
    return rows.toSorted((a, b) => key(b) - key(a)).map((r, i) => [i + 1, r] as const);
  }, [rows, sort]);
  const needle = q.toLowerCase();
  const list = needle ? ranked.filter(([, r]) => r[0] === q || (r[1] ?? "").toLowerCase().includes(needle) || r[0].toLowerCase().startsWith(needle)) : ranked;
  const pages = Math.ceil(list.length / PAGE) || 1;
  const page = Math.min(Math.max(Math.trunc(Number(params.get("page"))) || 1, 1), pages);
  const from = (page - 1) * PAGE;
  const shown = list.slice(from, from + PAGE);

  return (
    <>
      <div className="toolbar">
        <div className="field">
          <label htmlFor="q">Filter by name or identity</label>
          <input
            id="q"
            ref={input}
            type="search"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            placeholder="e.g. Helius or HEL1"
            defaultValue={q}
            onChange={(e) => {
              const v = e.target.value;
              clearTimeout(timer.current);
              timer.current = setTimeout(() => search(v), 160);
            }}
          />
        </div>
        <div className="field sort-by">
          <label htmlFor="sort">Rank by</label>
          <select id="sort" value={sort} onChange={(e) => sortBy(e.target.value)}>
            {Object.entries(SORTS).map(([k, [label]]) => (
              <option key={k} value={k}>
                {label}
              </option>
            ))}
          </select>
        </div>
        <CsvButton file={file} what="validators" head={CSV} rows={rows} />
        <p className="showing" role="status">
          {needle ? `${int(list.length)} of ${int(rows.length)} validators match “${q}”` : `${int(from + 1)}–${int(from + shown.length)} of ${int(rows.length)}`}
        </p>
      </div>
      {list.length ? (
        <table className="tbl vals" id="validators">
          <caption className="sr-only">Block leaders, ranked by {SORTS[sort][0].toLowerCase()}</caption>
          <thead>
            <tr>
              <th className="rk l" scope="col">
                <span aria-hidden="true">#</span>
                <span className="sr-only">Rank</span>
              </th>
              <th className="l" scope="col">
                Validator
              </th>
              <th className="l" scope="col">
                Client and place
              </th>
              {["stake", "slots", "value", "backrun", "rate"].map((k) => (
                <th key={k} scope="col" aria-sort={k === sort ? "descending" : undefined}>
                  <button type="button" onClick={() => sortBy(k)}>
                    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
                      <path d="M5 1.5v7M2 5.5l3 3 3-3" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
                    </svg>
                    {SORTS[k][0]}
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {shown.map(([rank, [id, name, client, city, country, stake, slots, , value, share, rate, backrun]]) => (
              <tr key={id}>
                <td className="rk l">{rank}</td>
                <th className="who" scope="row">
                  {name && <bdi>{name}</bdi>}
                  <span>
                    <a className="link mono" href={`https://solscan.io/account/${id}`} rel="noopener" title={id} aria-label={`Identity ${shortKey(id)} on Solscan`}>
                      {shortKey(id)}
                    </a>
                    <CopyButton text={id} what={`identity ${shortKey(id)}`} />
                  </span>
                </th>
                <td className="l at">
                  {client}
                  <small>{city && country && city !== country ? `${city}, ${country}` : (country ?? city ?? "Place not known")}</small>
                </td>
                <td data-label="Stake, SOL">{stake == null ? <span className="muted">Not known</span> : int(stake)}</td>
                <td data-label="Leader slots">{int(slots)}</td>
                <td className="c-usd" data-label="Arb value">
                  {exact(value)} <small>{value > 0 && share < 0.005 ? "<0.01%" : pct2(share)}</small>
                </td>
                <td data-label="From back-runs">{exact(backrun)}</td>
                <td data-label="Per 1,000 slots">{slots >= MIN_SLOTS ? exact(rate) : <span className="muted">Too few slots</span>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <div className="empty">
          <p>No validator that led a block in this window matches “{q}”. A longer window may have it.</p>
          <button
            className="btn"
            type="button"
            onClick={() => {
              if (input.current) input.current.value = "";
              input.current?.focus();
              search("");
            }}
          >
            Clear the filter
          </button>
        </div>
      )}
      <Pager page={page} pages={pages} table="validators" to={(p) => set("page", p > 1 ? String(p) : null)} />
    </>
  );
}
