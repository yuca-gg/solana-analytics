"use client";

import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { useOptimistic, useTransition } from "react";
import { DEFAULT_WINDOW, type TimeWindow, WINDOWS } from "@/lib/windows";

/// The window switch, bound to the URL's ?window= so a shared link opens the same window. The
/// pressed button moves at once; the page follows when the server has the window's figures. A
/// change replaces the history entry and keeps the scroll position, and starts a list at its page 1.
export function WindowSeg({ value }: { value: TimeWindow }) {
  const router = useRouter();
  const pathname = usePathname();
  const params = useSearchParams();
  const [shown, setShown] = useOptimistic(value);
  const [, start] = useTransition();
  const pick = (w: TimeWindow) =>
    start(() => {
      setShown(w);
      const q = new URLSearchParams(params);
      if (w === DEFAULT_WINDOW) q.delete("window");
      else q.set("window", w);
      q.delete("page");
      router.replace(q.size ? `${pathname}?${q}` : pathname, { scroll: false });
    });
  return (
    <div className="seg" role="group" aria-label="Window">
      {WINDOWS.map((w) => (
        <button key={w} type="button" aria-pressed={w === shown} onClick={() => w !== shown && pick(w)}>
          {w}
        </button>
      ))}
    </div>
  );
}
