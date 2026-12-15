import Link from "next/link";
import { Logo } from "@/components/Logo";
import { sameNameText, shortKey } from "@/format";
import type { Copy, Ident } from "@/lib/atlas";

/// A token in a list: logo, name (a link when it has a page) and, below, symbol, short mint and, when
/// given, type. A token CoinGecko does not list shows its mint as its name; one with the name of a
/// listed coin says so.
export function TokenCell({ m, id, band, href, copy = null, unlisted = false, type }: { m: string; id: Ident | null; band: number; href: string | null; copy?: Copy | null; unlisted?: boolean; type?: string }) {
  const name = id?.[0] || copy?.[0] || shortKey(m);
  return (
    <div className="tok-cell">
      <Logo image={id?.[2] ?? null} symbol={id?.[1] ?? null} mint={m} band={band} />
      <div>
        {href ? (
          <Link className="tok-name" href={href}>
            {name}
          </Link>
        ) : (
          <span className="tok-name">{name}</span>
        )}
        <span className="tok-sub">
          {id?.[1] && `${id[1]} · `}
          {id || copy || !unlisted ? (
            <span className="mono" title={m}>
              {shortKey(m)}
            </span>
          ) : (
            <span title={m}>Not listed on CoinGecko</span>
          )}
          {type && ` · ${type}`}
        </span>
        {copy && (
          <span className="tok-copy">
            <svg width="11" height="11" viewBox="0 0 12 12" aria-hidden="true">
              <path d="M6 1a5 5 0 1 0 0 10A5 5 0 0 0 6 1zM6 5.5v3M6 3.3v.1" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
            </svg>
            {sameNameText(copy[1])}
          </span>
        )}
      </div>
    </div>
  );
}
