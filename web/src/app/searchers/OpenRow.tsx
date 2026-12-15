"use client";

import { type ReactNode, useId, useState } from "react";

/// A table row whose button opens a second row under it with the rest of its figures.
export function OpenRow({ cells, columns, what, children }: { cells: ReactNode; columns: number; what: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  return (
    <>
      <tr className={open ? "open" : undefined}>
        {cells}
        <td className="c-open">
          <button type="button" aria-expanded={open} aria-controls={id} aria-label={`Details of ${what}`} onClick={() => setOpen(!open)}>
            Details
            <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
              <path d="m2.5 4.5 3.5 3.5 3.5-3.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </button>
        </td>
      </tr>
      <tr className="detail" id={id} hidden={!open}>
        <td colSpan={columns + 1}>{children}</td>
      </tr>
    </>
  );
}
