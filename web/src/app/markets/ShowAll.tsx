"use client";

import { type ReactNode, useState } from "react";

/// A table body cut to its first `shown` rows, and the button under the table that lists the rest.
export function ShowAll({ id, head, rows, shown, what }: { id: string; head: ReactNode; rows: ReactNode[]; shown: number; what: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <table className="tbl" id={id} tabIndex={-1}>
        {head}
        <tbody>{open ? rows : rows.slice(0, shown)}</tbody>
      </table>
      {rows.length > shown && (
        <button className="all" type="button" aria-controls={id} aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? `Show the top ${shown} only` : `Show all ${rows.length} ${what}`}
        </button>
      )}
    </>
  );
}
