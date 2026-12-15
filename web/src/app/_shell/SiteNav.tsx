"use client";

import Link from "next/link";
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { type FormEvent, Suspense, useEffect, useRef, useState } from "react";
import { isSolanaAddress } from "@/base58";
import { parseWindow, windowQuery } from "@/lib/windows";

// The site's chrome: the sidebar with the mark, the grouped pages, the theme switch and the credits,
// and the mint search the top bar holds. On a narrow screen the sidebar is a strip whose Menu button
// opens the rest of it.

const under = (base: string) => (p: string) => p === base || p.startsWith(`${base}/`);
const GROUPS = [
  {
    name: "Market",
    links: [
      { href: "/", label: "Overview", match: (p: string) => p === "/", icon: "M2.5 2.5h4.5v6H2.5zM9 2.5h4.5v3.5H9zM9 8.5h4.5v5H9zM2.5 11h4.5v2.5H2.5z" },
      { href: "/tokens", label: "Tokens", match: (p: string) => under("/tokens")(p) || p.startsWith("/token/"), icon: "M2.5 4h1M2.5 8h1M2.5 12h1M6 4h7.5M6 8h7.5M6 12h5" },
    ],
  },
  {
    name: "Arbitrage",
    links: [
      { href: "/arbs", label: "Arbs", match: (p: string) => under("/arbs")(p) || p.startsWith("/arb/"), icon: "M2.5 6.5a5.6 5.6 0 0 1 10.6-.6M13.5 2.5V6H10M13.5 9.5a5.6 5.6 0 0 1-10.6.6M2.5 13.5V10H6" },
      { href: "/landing", label: "How arbs land", match: under("/landing"), icon: "M8 2v8M4.8 7 8 10.2 11.2 7M2.5 13.5h11" },
      { href: "/searchers", label: "Searchers", match: under("/searchers"), icon: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9ZM10.3 10.3l3.2 3.2" },
      { href: "/apps", label: "Apps", match: under("/apps"), icon: "M5 1.5h6a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1ZM7 12h2" },
      { href: "/markets", label: "Pools & DEXes", match: under("/markets"), icon: "M8 1.5s4.5 4.7 4.5 8a4.5 4.5 0 0 1-9 0c0-3.3 4.5-8 4.5-8Z" },
    ],
  },
  {
    name: "Network",
    links: [
      { href: "/schedulers", label: "Schedulers", match: under("/schedulers"), icon: "M2.5 3h6v2.5h-6zM5.5 6.8h8v2.5h-8zM4 10.6h6v2.5H4z" },
      { href: "/validators", label: "Validators", match: under("/validators"), icon: "M2.5 2.5h11v4.5h-11zM2.5 9h11v4.5h-11zM5 4.75h.1M5 11.25h.1" },
    ],
  },
  { name: "About", links: [{ href: "/methodology", label: "Methodology", match: under("/methodology"), icon: "M8 4.2C6.7 3.2 4.7 2.8 2.5 2.8v9.4c2.2 0 4.2.4 5.5 1.4 1.3-1 3.3-1.4 5.5-1.4V2.8c-2.2 0-4.2.4-5.5 1.4ZM8 4.2v9.4" }] },
];

/// The Atlas mark: a long tail drawn in the leakage strata, tallest and deepest first.
export function Mark() {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" aria-hidden="true">
      <rect x="0" y="2" width="3" height="6" fill="var(--s5)" />
      <rect x="0" y="9" width="3" height="6" fill="var(--s3)" />
      <rect x="0" y="16" width="3" height="6" fill="var(--s1)" />
      <rect x="4" y="9" width="3" height="6" fill="var(--s3)" />
      <rect x="4" y="16" width="3" height="6" fill="var(--s1)" />
      <rect x="8" y="13" width="3" height="2" fill="var(--s3)" />
      <rect x="8" y="16" width="3" height="6" fill="var(--s1)" />
      <rect x="12" y="16" width="3" height="6" fill="var(--s1)" />
      <rect x="16" y="18" width="3" height="4" fill="var(--s1)" />
      <rect x="20" y="20" width="3" height="2" fill="var(--s1)" />
    </svg>
  );
}

function Home({ wq, onPick }: { wq: string; onPick: () => void }) {
  return (
    <Link className="mark" href={`/${wq}`} onClick={onPick}>
      <Mark />
      <b>Long Tail MEV Atlas</b>
    </Link>
  );
}

function Groups({ pathname, wq, onPick }: { pathname: string | null; wq: string; onPick: () => void }) {
  return GROUPS.map((g) => (
    <div className="nav-group" key={g.name}>
      <p id={`nav-${g.name}`}>{g.name}</p>
      <ul aria-labelledby={`nav-${g.name}`}>
        {g.links.map((l) => (
          <li key={l.href}>
            <Link href={`${l.href}${wq}`} onClick={onPick} aria-current={pathname != null && l.match(pathname) ? "page" : undefined}>
              <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
                <path d={l.icon} fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
              </svg>
              {l.label}
            </Link>
          </li>
        ))}
      </ul>
    </div>
  ));
}

// The links read the URL (the current page, the chosen window), which a prerendered shell does not
// have: they sit in Suspense boundaries whose fallbacks are the same links, plain.
const useWq = () => windowQuery(parseWindow(useSearchParams().get("window")));
const LiveHome = (p: { onPick: () => void }) => <Home wq={useWq()} {...p} />;
const LiveGroups = (p: { onPick: () => void }) => <Groups pathname={usePathname()} wq={useWq()} {...p} />;

/// Opens a token page from a pasted mint, in the window the reader is on.
export function MintSearch() {
  const router = useRouter();
  const input = useRef<HTMLInputElement>(null);
  const [error, setError] = useState<string | null>(null);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const m = (input.current?.value ?? "").trim();
    const msg = m === "" ? "Paste a token mint address to open its page." : !isSolanaAddress(m) ? "That is not a Solana address. Check that the whole mint was pasted." : null;
    setError(msg);
    if (msg) return input.current?.focus();
    router.push(`/token/${m}${windowQuery(parseWindow(new URLSearchParams(location.search).get("window")))}`);
  };
  return (
    <form className="search" role="search" noValidate onSubmit={submit}>
      <label className="sr-only" htmlFor="mint">
        Token mint
      </label>
      <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="7" cy="7" r="5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        <path d="m11 11 3.5 3.5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
      <input
        ref={input}
        id="mint"
        name="mint"
        type="text"
        placeholder="Paste a token mint"
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        enterKeyHint="go"
        aria-describedby="mint-err"
        aria-invalid={error != null || undefined}
        onChange={() => error != null && setError(null)}
      />
      <p className="err" id="mint-err" role="alert" hidden={error == null}>
        {error}
      </p>
    </form>
  );
}

/// The theme switch: shows the current theme and flips it. The choice persists; without one the
/// system setting rules, and a change to it is followed.
function ThemeButton() {
  const [dark, setDark] = useState(true);
  useEffect(() => {
    const sync = () => setDark(document.documentElement.dataset.theme !== "light");
    sync();
    const mq = matchMedia("(prefers-color-scheme: light)");
    const onChange = (e: MediaQueryListEvent) => {
      let stored = null;
      try {
        stored = localStorage.getItem("atlas-theme");
      } catch {}
      if (stored) return;
      document.documentElement.dataset.theme = e.matches ? "light" : "dark";
      sync();
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);
  const flip = () => {
    const next = dark ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem("atlas-theme", next);
    } catch {}
    setDark(!dark);
  };
  return (
    <button className="theme-btn" type="button" role="switch" aria-checked={dark} onClick={flip}>
      <svg className="moon" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <path d="M13.5 9.6A5.8 5.8 0 0 1 6.4 2.5a5.8 5.8 0 1 0 7.1 7.1Z" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
      </svg>
      <svg className="sun" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" strokeWidth="1.5" />
        <path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
      Dark theme
      <span className="track" aria-hidden="true" />
    </button>
  );
}

export function SiteNav() {
  const [open, setOpen] = useState(false);
  const menu = useRef<HTMLButtonElement>(null);
  const close = () => setOpen(false);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setOpen(false);
      menu.current?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);
  return (
    <header className={`side${open ? " open" : ""}`}>
      <Suspense fallback={<Home wq="" onPick={close} />}>
        <LiveHome onPick={close} />
      </Suspense>
      <button ref={menu} className="menu-btn" type="button" aria-expanded={open} aria-controls="side-body" onClick={() => setOpen((o) => !o)}>
        <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
          <path d={open ? "m3.5 3.5 9 9M12.5 3.5l-9 9" : "M2 4h12M2 8h12M2 12h12"} stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
        Menu
      </button>
      <div className="side-body" id="side-body">
        <nav aria-label="Pages">
          <Suspense fallback={<Groups pathname={null} wq="" onPick={close} />}>
            <LiveGroups onPick={close} />
          </Suspense>
        </nav>
        <div className="side-foot">
          <ThemeButton />
          <p>
            By Yuca. Token names, logos and categories from{" "}
            <a className="link" href="https://www.coingecko.com" rel="noreferrer">
              CoinGecko
            </a>
            .
          </p>
        </div>
      </div>
    </header>
  );
}
