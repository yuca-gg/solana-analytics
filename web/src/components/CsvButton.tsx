"use client";

import { type Cell, toCsv } from "@/lib/csv";

type Source = { head: readonly string[]; rows: readonly (readonly Cell[])[] } | { href: string };

/// Downloads a table as CSV, every row of it. The browser builds the file from the rows it is given; a
/// list too long to send with its page gives the address of the file instead.
export function CsvButton({ file, what, ...from }: { file: string; what: string } & Source) {
  const label = (
    <>
      <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
        <path d="M8 2v8M4.5 7 8 10.5 11.5 7M2.5 13.5h11" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
      Download CSV<span className="sr-only"> of {what}</span>
    </>
  );
  if ("href" in from)
    return (
      <a className="csv" href={from.href} download={file}>
        {label}
      </a>
    );
  return (
    <button
      type="button"
      className="csv"
      onClick={() => {
        // The byte order mark is how Excel knows the names in it are UTF-8.
        const url = URL.createObjectURL(new Blob(["﻿", toCsv(from.head, from.rows)], { type: "text/csv;charset=utf-8" }));
        const a = Object.assign(document.createElement("a"), { href: url, download: file });
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 10_000);
      }}
    >
      {label}
    </button>
  );
}
