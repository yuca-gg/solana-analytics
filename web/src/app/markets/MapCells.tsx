"use client";

import { type ReactNode, useRef } from "react";

/// The treemap's list. Touch has no hover and most cells are too small for a name, so there the first
/// tap on a cell shows its figures and a second opens the pool, as on the leakage map.
export function MapCells({ children }: { children: ReactNode }) {
  const shown = useRef<Element | null>(null);
  return (
    <ul
      className="map"
      onClick={(e) => {
        const a = (e.target as Element).closest("a");
        if (!a || a === shown.current || !matchMedia("(hover: none)").matches) return;
        e.preventDefault();
        a.focus();
        shown.current = a;
      }}
      onBlur={() => {
        shown.current = null;
      }}
    >
      {children}
    </ul>
  );
}
