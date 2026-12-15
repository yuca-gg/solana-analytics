"use client";

import { useEffect, useRef } from "react";

const SECTIONS = [
  ["long-tail", "Long-tail tokens"],
  ["leakage", "Leakage and arbs"],
  ["volume", "Non-wash volume"],
  ["backruns", "Back-runs, apps and pools"],
  ["feed", "The arb feed"],
  ["prices", "Prices on the token page"],
  ["windows", "Windows and buckets"],
  ["schedulers", "Block schedulers"],
  ["validators", "Validators"],
  ["sources", "Sources and updates"],
  ["limits", "Known limits"],
] as const;

/// The contents rail. It marks the section being read: the last one whose top has passed a third of
/// the viewport, or the last section at the bottom of the page.
export function Toc() {
  const nav = useRef<HTMLElement>(null);
  useEffect(() => {
    const links = [...nav.current!.querySelectorAll("a")].map((a) => [document.getElementById(a.hash.slice(1)), a] as const);
    let raf = 0;
    const mark = () => {
      raf = 0;
      let cur = links[0];
      for (const l of links) if (l[0] && l[0].getBoundingClientRect().top <= innerHeight / 3) cur = l;
      if (innerHeight + scrollY >= document.documentElement.scrollHeight - 2) cur = links[links.length - 1];
      for (const l of links) l === cur ? l[1].setAttribute("aria-current", "location") : l[1].removeAttribute("aria-current");
    };
    const onScroll = () => {
      raf ||= requestAnimationFrame(mark);
    };
    addEventListener("scroll", onScroll, { passive: true });
    mark();
    return () => {
      removeEventListener("scroll", onScroll);
      cancelAnimationFrame(raf);
    };
  }, []);
  return (
    <nav className="toc" aria-labelledby="toc-h" ref={nav}>
      <h2 id="toc-h">On this page</h2>
      <ol>
        {SECTIONS.map(([id, label]) => (
          <li key={id}>
            <a href={`#${id}`}>{label}</a>
          </li>
        ))}
      </ol>
    </nav>
  );
}
