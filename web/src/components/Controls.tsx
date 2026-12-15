import type { Schemas } from "@/lib/atlasApi";
import { dayTime, span } from "@/format";
import { SECS, SPAN, type TimeWindow } from "@/lib/windows";
import { WindowSeg } from "./WindowSeg";

interface PeriodProps {
  w: TimeWindow;
  window: Schemas["Window"] | null;
  line: string;
  live: string;
}

/// The lines under a page's title: what the window covers, a plain note when it starts before the
/// retained history, and a polite announcement of a switch for screen readers.
export function Period({ w, window, line, live }: PeriodProps) {
  return (
    <>
      <p>{line}</p>
      {window?.partial && (
        <p className="partial">
          Partial window. Our data starts on {dayTime(window.start_time)} UTC, so this window covers{" "}
          <b>
            {span(window.covered_seconds)} of the {SPAN[w]}
          </b>{" "}
          ({Math.round((window.covered_seconds / SECS[w]) * 100)}%).
        </p>
      )}
      <p className="sr-only" role="status">
        {live}
      </p>
    </>
  );
}

/// The window switch with its period, for a page whose title block is not a PageHead.
export const Controls = (p: PeriodProps) => (
  <div className="controls">
    <WindowSeg value={p.w} />
    <Period {...p} />
  </div>
);
