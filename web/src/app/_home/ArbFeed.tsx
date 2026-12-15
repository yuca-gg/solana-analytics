"use client";

import Link from "next/link";
import { type FocusEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Logo } from "@/components/Logo";
import { Panel } from "@/components/Panel";
import { dexName, exact, money, shortKey } from "@/format";
import type { Loaded } from "@/lib/data";
import { type ArbFeed as Feed, type FeedRow, LANDED, type Landed, type Play, POLL_MS, add, advance, due, follow, isLive, label, replay, rows } from "@/lib/feed";
import { NotConnected } from "../_shell/NotConnected";

const TICK_MS = 100;
const RETRY_MS = 5000;

/// The arbs of the long tail as they land, newest first, each with the trade it followed. Live when
/// the API follows the chain, else a replay of saved arbs; `label` in lib/feed.ts says which.
export function ArbFeed({ wq }: { wq: string }) {
  const [missing, setMissing] = useState<Loaded<Feed> | null>(null);
  const [list, setList] = useState<FeedRow[] | null>(null);
  const [[word, detail], setLabel] = useState<[string, string]>(["", ""]);
  const [paused, setPaused] = useState(false);
  const [held, setHeld] = useState(false);
  // What holds the list still, read by the clock below.
  const still = useRef({ paused: false, pointer: false, focus: false });
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let play: Play | null = null;
    let feed = { source: "snapshot" as Loaded<Feed>["source"], age: 0, at: 0, cursor: "" };
    let asking: AbortController | null = null;
    let next: ReturnType<typeof setTimeout> | undefined;
    let clock: ReturnType<typeof setInterval> | undefined;

    const tick = () => {
      if (!play) return;
      const { paused, pointer, focus } = still.current;
      const was = play;
      play = advance(was, performance.now(), !paused && !pointer && !focus);
      const [from, to] = [due(was), due(play)];
      if (to !== from) setList(rows(play));
      for (const a of play.arbs.slice(from, to)) dispatchEvent(new CustomEvent<Landed>(LANDED, { detail: { mint: a.mint, usd: a.profit_usd } }));
      const l = label(play, feed.source, feed.age + Date.now() - feed.at);
      setLabel((o) => (o[0] === l[0] && o[1] === l[1] ? o : l));
    };

    const ask = async () => {
      clearTimeout(next);
      asking?.abort();
      const me = (asking = new AbortController());
      let wait = POLL_MS;
      try {
        const res = await fetch(`/api/arb-feed${feed.cursor ? `?cursor=${encodeURIComponent(feed.cursor)}` : ""}`, { signal: AbortSignal.any([me.signal, AbortSignal.timeout(30_000)]) });
        const answer: Loaded<Feed> = await res.json();
        if (me.signal.aborted) return;
        const { source, data, error } = answer;
        if (data) {
          feed = { source, age: data.age_ms, at: Date.now(), cursor: data.next_cursor };
          if (play) play = add(play, data.arbs);
          else {
            play = isLive(source, data.age_ms) ? follow(data.arbs) : replay(data.arbs);
            setMissing(null);
            setList(rows(play));
          }
          tick();
          if (play.mode === "replay") return;
        } else {
          if (!play) setMissing(answer);
          if (!error) return; // nothing to ask: no saved file, or no API set up
          wait = Math.max(RETRY_MS, (error.retryAfter ?? 0) * 1000);
        }
      } catch {
        if (me.signal.aborted) return;
        wait = RETRY_MS;
      }
      next = setTimeout(ask, wait);
    };

    const onVisible = () => {
      clearInterval(clock);
      if (document.hidden) {
        asking?.abort();
        clearTimeout(next);
        return;
      }
      tick();
      clock = setInterval(tick, TICK_MS);
      if (play?.mode === "replay") return;
      // A live feed asks for its latest arbs, not for all that landed behind the hidden tab.
      feed.cursor = "";
      void ask();
    };
    onVisible();
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      clearInterval(clock);
      clearTimeout(next);
      asking?.abort();
    };
  }, []);

  // The list moves down by the height of its new rows. Moves add up, so a row that lands during
  // another's move does not cut it short.
  const ol = useRef<HTMLOListElement>(null);
  const top = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    const first = ol.current?.firstElementChild as HTMLElement | null | undefined;
    const old = top.current;
    top.current = first ?? null;
    if (!first || !old?.isConnected || old === first || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const dy = old.offsetTop - first.offsetTop;
    ol.current!.animate([{ transform: `translateY(${-dy}px)` }, { transform: "translateY(0)" }], { duration: 260, easing: "cubic-bezier(0.16, 1, 0.3, 1)", composite: "add" });
  }, [list]);

  const hold = (by: "pointer" | "focus") => {
    still.current[by] = true;
    setHeld(true);
  };
  const release = (by: "pointer" | "focus") => {
    still.current[by] = false;
    setHeld(still.current.pointer || still.current.focus);
    if (!still.current.paused && !still.current.pointer && !still.current.focus) box.current?.scrollTo({ top: 0 });
  };
  const toggle = () => {
    still.current.paused = !paused;
    setPaused(!paused);
    if (paused) box.current?.scrollTo({ top: 0 });
  };

  let body: ReactNode;
  if (missing) body = <NotConnected loaded={missing} what="the arb feed" />;
  else
    body = (
      <>
        <div className="feed-bar">
          <p>
            <b>{word && (paused || held) ? `${word}, paused` : word}</b>
            <span>{detail}</span>
          </p>
          <button type="button" onClick={toggle} disabled={!list}>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
              {paused ? <path d="M2.5 1v10l8-5z" /> : <path d="M2 1h3v10H2zM7 1h3v10H7z" />}
            </svg>
            {paused ? "Resume" : "Pause"}
            <span className="sr-only"> the arb feed</span>
          </button>
        </div>
        <div
          className={`feed-list${paused ? " still" : ""}`}
          ref={box}
          onPointerEnter={(e) => {
            if (e.pointerType !== "touch") hold("pointer");
          }}
          onPointerLeave={() => release("pointer")}
          onFocus={(e: FocusEvent<HTMLElement>) => {
            if (e.target.matches(":focus-visible")) hold("focus");
          }}
          onBlur={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget)) release("focus");
          }}
        >
          {list?.length ? (
            <ol ref={ol} aria-label="Arbs, newest first">
              {list.map((a) => (
                <Row key={a.signature} a={a} wq={wq} />
              ))}
            </ol>
          ) : (
            <p className="none">{list ? "No arb to show yet." : "Loading arbs…"}</p>
          )}
        </div>
        <p className="feed-hint">Point at the list, or move into it with Tab, to hold it still.</p>
      </>
    );
  return (
    <Panel title="Arbs as they land" hint="Long-tail arbs of $0.01 and up, newest first, with their profit before costs. A back-run also shows the trade it followed." span={4} className="feed">
      {body}
    </Panel>
  );
}

/// "Axiom buy of $1.24K", "Sell of $420", "Trade".
function trade(app: string | null, { side, value_usd: v }: NonNullable<FeedRow["trigger"]>): string {
  const what = `${app ? `${app} ` : ""}${side ?? "trade"}`;
  return `${what[0].toUpperCase()}${what.slice(1)}${v == null ? "" : ` of ${v < 0.01 ? "under $0.01" : money(v)}`}`;
}

function Row({ a, wq }: { a: FeedRow; wq: string }) {
  const [name, symbol, image] = a.token ?? [null, null, null];
  const sym = symbol || name || shortKey(a.mint);
  const n = a.trigger_distance;
  return (
    <li className={a.profit_usd >= 10 ? "big huge" : a.profit_usd >= 1 ? "big" : undefined}>
      <Logo image={image} symbol={symbol} mint={a.mint} band={-1} size={28} />
      <span className="sym" title={name ? `${name}, ${a.mint}` : a.mint}>
        {a.page ? (
          <Link className="tok-name" href={`/token/${a.mint}${wq}`} prefetch={false}>
            {sym}
          </Link>
        ) : (
          <span className="tok-name">{sym}</span>
        )}
      </span>
      {a.trigger && (
        <span className="why">
          {trade(a.app, a.trigger)}
          {n != null && <span>, {n === 1 ? "next transaction" : `${n} transactions later`}</span>}
        </span>
      )}
      <span className="route">{a.route.map(dexName).join(" → ")}</span>
      <span className="usd" title={exact(a.profit_usd)}>
        <span className="sr-only">Profit </span>
        {money(a.profit_usd)}
      </span>
      <a className="tx" href={`https://solscan.io/tx/${a.signature}`} rel="noopener" title="Open the arb on Solscan" aria-label={`Transaction ${shortKey(a.signature)} on Solscan`}>
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M4.5 2H2v8h8V7.5M7 1.5h3.5V5M10.3 1.7 5.5 6.5" />
        </svg>
      </a>
    </li>
  );
}
