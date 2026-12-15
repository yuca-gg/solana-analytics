import type { Metadata } from "next";
import type { ReactNode } from "react";
import { CoinGeckoCredit } from "@/components/CoinGecko";
import { MintSearch, SiteNav } from "./_shell/SiteNav";
import { barlow, barlowCondensed, redHatMono } from "./fonts";
import "./globals.css";

export const metadata: Metadata = {
  title: { default: "Long Tail MEV Atlas", template: "%s · Long Tail MEV Atlas" },
  description: "How many dollars arbitrageurs take from each long-tail Solana token per $1,000 of its non-wash trading volume.",
  icons: {
    icon: [
      { url: "/favicon.svg", type: "image/svg+xml" },
      { url: "/favicon-32-dark.png", sizes: "32x32", media: "(prefers-color-scheme: dark)" },
      { url: "/favicon-32-light.png", sizes: "32x32", media: "(prefers-color-scheme: light)" },
    ],
  },
};

// Set the theme before first paint: a stored choice wins, else the system setting.
const THEME = `(function(){var t=null;try{t=localStorage.getItem("atlas-theme")}catch(e){}if(t!=="light"&&t!=="dark")t=matchMedia("(prefers-color-scheme: light)").matches?"light":"dark";document.documentElement.dataset.theme=t})()`;

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    // The head script changes data-theme before React hydrates.
    <html lang="en" data-theme="dark" suppressHydrationWarning className={`${barlow.variable} ${barlowCondensed.variable} ${redHatMono.variable}`}>
      <head>
        <script dangerouslySetInnerHTML={{ __html: THEME }} />
      </head>
      <body>
        <a className="skip" href="#main">
          Skip to content
        </a>
        <div className="shell">
          <SiteNav />
          <div className="page">
            <div className="topbar wrap">
              <CoinGeckoCredit />
              <MintSearch />
            </div>
            {children}
          </div>
        </div>
      </body>
    </html>
  );
}
