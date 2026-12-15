# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

- Web app in `web/`: Next.js 16 (App Router, Cache Components) and React 19. Styles are plain CSS,
  one shared stylesheet and one per page; charts are hand-written SVG and HTML. No CSS framework and
  no chart library. `DESIGN.md` holds the visual system.
- CoinGecko calls run server-side in the Next app; the key never reaches the browser.
- Arb and volume data comes from the Atlas API, read-only. A snapshot mode
  (`DATA_SOURCE=snapshot`) reads committed JSON so the app runs with no keys.
- Rust crates in `crates/`: the public Solana analytics code: arb detection, its command-line checker and
  the API.

## Users

Primary: analysts and researchers who study MEV and market microstructure on Solana and want to
compare tokens, trading apps, pools and block schedulers on a common measure.

For the hackathon, the judges of the CoinGecko + Superteam "Long Tail" Analytics track also read
it: they judge whether the insight is original, correct and worth sharing, and must be able to run
it from the README.

## Product Purpose

Solana Analytics is Yuca's public analytics. Its first surface, the Long Tail MEV Atlas, shows how
much arbitrageurs extract from each long-tail Solana token, in which pool and DEX, and after whose
trades. The central question: which tokens leak the most value per dollar traded, and where does it
happen?

Success: an analyst can rank tokens by leakage, open one and see where and how it leaks, and
compare apps, pools, schedulers and validators, with numbers they can trust and cite.

## Positioning

Public Solana arbitrage explorers already show live arbs and profit per token. The Atlas measures
leakage against the token's own volume with wash trading removed, and puts it next to the pools it
went through and the trades that came before the arbs: which app sent them, and how soon after the
arb landed. The arb data comes from our internal database, which classifies arbs block by block for the
whole chain about a second behind the tip.

## Operating Context

- Main metric: leakage rate, the dollars arbitrageurs take per $1,000 traded in the token, counting
  only non-wash volume.
- Second measure: back-run value, the profit of arbs that landed right after an identified trade in
  the same block. Per app it is set against the app's own long-tail volume. It is value a trade left
  in the pools, never money an app, a DEX or a validator took from its users.
- Windows: last hour, 24 hours, 7 days and 30 days.
- CoinGecko supplies token context: market cap, volume, categories, pools with liquidity, OHLCV,
  holders and authorities.
- Arb profit is already in SOL or stablecoins; our data converts SOL to USD at the slot's
  price.

## Capabilities and Constraints

- Screens: overview (headline figures, the leakage map, a preview of the other pages); token list;
  token page (pools and DEXes, arb over time, leakage); arbs (over time, size, the long tail's
  share of all arbs, the largest arbs); one arb, swap by swap; how arbs land (recorded Jito tips,
  costs, distance from the trigger); searchers and their programs; apps; pools and DEX pairs; block
  schedulers; validators; methodology. The main tables download as CSV. Pasting a mint opens its page.
- Top lists and map labels name only tokens with a CoinGecko coin; every token stays on the map and
  in the list. A mint that has no CoinGecko coin but uses a listed coin's name and symbol is
  marked as a name match; the mark makes no judgment about the token.
- The largest searchers are listed by fee payer address, which is public on chain. The Atlas never
  says who runs one. Addresses are named on the Searchers page and on an arb's own page.
- Every long-tail token has a type (memecoin, AI, launchpad and so on) from CoinGecko. The Arbs page
  has the one figure that counts every arb: the long tail's share of the whole.
- Not built: fragmentation against leakage, live "leaking now".
- Validators are named by the name they published on chain. The page
  describes blocks; it never says a validator took the value.
- The Atlas API is rate limited and backed by a small machine: every view uses the fixed
  endpoints and cached aggregates, never ad hoc queries.
- No API key is ever committed. Leaked keys or fabricated results disqualify the hackathon entry.
- Interface language: English only.

## Brand Commitments

Named "Long Tail MEV Atlas", by Yuca: Yuca appears as the author in the footer and README, the
product keeps its own name.

## Evidence on Hand

- Live aggregates through the Atlas API, and committed snapshots for keyless runs.
- No testimonials, users, press or partner logos exist. Do not invent any.

## Product Principles

- Every number is traceable: each metric states its source and window, and the methodology is
  public.
- Normalize before ranking: leakage is shown per dollar of non-wash volume, so a small token and a
  large one compare fairly.
- Totals come with context: every total sits next to what explains it (pools,
  apps, scheduler).
- Cheap to serve: views read precomputed aggregates and tolerate the API being slow or down.
