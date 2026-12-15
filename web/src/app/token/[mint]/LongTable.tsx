"use client";

import { type ReactNode, useState } from "react";

const SHOWN = 10;

/// A table that opens on its first ten rows, with a button under it that shows the rest.
export function LongTable({ id, head, rows, what }: { id: string; head: ReactNode; rows: ReactNode[]; what: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <div className="tbl-wrap">
        <table className="tbl" id={id}>
          <thead>{head}</thead>
          <tbody>{open ? rows : rows.slice(0, SHOWN)}</tbody>
        </table>
      </div>
      {rows.length > SHOWN && (
        <button className="rest" type="button" aria-controls={id} aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? `Show the first ${SHOWN} ${what}` : `Show all ${rows.length} ${what}`}
        </button>
      )}
    </>
  );
}
