import type { Metadata } from "next";
import Link from "next/link";
import { PageHead } from "@/components/PageHead";
import { SiteFooter } from "@/components/SiteFooter";

export const metadata: Metadata = { title: "Page not found" };

export default function NotFound() {
  return (
    <>
      <main id="main" tabIndex={-1}>
        <div className="wrap">
          <PageHead title="Page not found">
            <p>
              Nothing lives at this address. If you pasted a token mint, check that the whole address was copied: a Solana mint is 32 to 44 base58 characters.{" "}
              <Link className="link" href="/tokens">
                Find a token in the list of all tokens
              </Link>
            </p>
          </PageHead>
        </div>
      </main>
      <SiteFooter sources="" />
    </>
  );
}
