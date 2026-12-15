"use client";

import { type ReactNode, useState } from "react";

/// A long list: its first `shown` rows, and a button under them that lists the rest. `id` is also the
/// table's class, for its columns and its cards on a narrow screen.
export function ArbTable({ id, shown, what, head, rows }: { id: string; shown: number; what: string; head: ReactNode; rows: ReactNode[] }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <table className={`tbl ${id}`} id={id}>
        {head}
        <tbody>{open ? rows : rows.slice(0, shown)}</tbody>
      </table>
      {rows.length > shown && (
        <button className="show" type="button" aria-controls={id} aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? `Show the top ${shown} only` : `Show all ${rows.length} ${what}`}
        </button>
      )}
    </>
  );
}
