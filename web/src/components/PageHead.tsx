import type { ReactNode } from "react";
import type { TimeWindow } from "@/lib/windows";
import { WindowSeg } from "./WindowSeg";

/// A page's title and its window switch, in the same place on every page. `children` is the line
/// under the title: the period covered, and whether the window is partial.
export const PageHead = ({ title, window, children }: { title: string; window?: TimeWindow; children?: ReactNode }) => (
  <header className="page-head">
    <div>
      <h1>{title}</h1>
      {children}
    </div>
    {window && <WindowSeg value={window} />}
  </header>
);
