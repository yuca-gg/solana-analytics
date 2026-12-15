import Link from "next/link";

/// The footer: what the page's figures come from, and the byline.
export function SiteFooter({ sources, method = true }: { sources: string; method?: boolean }) {
  return (
    <footer>
      <div className="wrap">
        <p>{sources}</p>
        <p className="by">
          Long Tail MEV Atlas, by Yuca.
          {method && (
            <>
              {" "}
              <Link className="link" href="/methodology">
                Read how leakage is measured
              </Link>
            </>
          )}
        </p>
      </div>
    </footer>
  );
}
