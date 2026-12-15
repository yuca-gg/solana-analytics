---
name: Long Tail MEV Atlas
description: Where long-tail Solana tokens leak value to arbitrage, measured per dollar traded.
colors:
  # Dark theme, "the plate at night". Light values are under Colors below.
  ground: "#14110d"
  plate: "#1a1712"
  raised: "#25211b"
  rule: "#37322c"
  rule-strong: "#524c44"
  ink: "#f0ebde"
  ink-2: "#cdc7b9"
  ink-muted: "#aba497"
  accent: "#90bce9"
  fail: "#f2a999"
  qty: "#bab3a5"
  arb: "#d083cb"
  arb-soft: "#8a5586"
  s0-no-arb: "#847f78"
  s1-under-1c: "#edd6ad"
  s2-1c-10c: "#eab978"
  s3-10c-1: "#e89847"
  s4-1-10: "#df772a"
  s5-10-up: "#ce5914"
typography:
  page-title:
    fontFamily: "Barlow Condensed, Barlow, ui-sans-serif, system-ui, sans-serif"
    fontSize: "clamp(2rem, 1.6rem + 1.2vw, 2.625rem)"
    fontWeight: 700
    lineHeight: 1.05
    letterSpacing: "-0.01em"
  panel-title:
    fontFamily: "Barlow Condensed, Barlow, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.375rem"
    fontWeight: 600
    lineHeight: 1.15
  figure:
    fontFamily: "Barlow Condensed, Barlow, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.875rem"
    fontWeight: 600
    lineHeight: 1.1
    fontFeature: "\"tnum\""
  body:
    fontFamily: "Barlow, ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 400
    lineHeight: 1.5
  small:
    fontFamily: "Barlow, ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.45
  identifier:
    fontFamily: "Red Hat Mono, ui-monospace, SF Mono, Menlo, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
    lineHeight: 1.3
rounded:
  hairline: "1px"
  plate: "2px"
  control: "3px"
  seg: "4px"
  logo: "50%"
spacing:
  sidebar: "224px"
  page: "1480px"
  panel-gap: "20px"
  gutter: "clamp(16px, 3.2vw, 40px)"
  rail: "196px"
  measure: "60ch"
  control: "36px"
  control-touch: "44px"
components:
  panel:
    backgroundColor: "{colors.plate}"
    rounded: "{rounded.plate}"
    padding: "18px 20px 16px"
  seg:
    backgroundColor: "{colors.plate}"
    rounded: "{rounded.seg}"
  seg-on:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.ink}"
  input:
    backgroundColor: "{colors.plate}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "{spacing.control}"
  button:
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "{spacing.control}"
---

# Design System: Long Tail MEV Atlas

## Overview

The Atlas is a survey, and its world is the **Survey Plate**: an engraved survey sheet that reads
as a plate at night in the dark theme and as cool map paper by day in the light one. It is laid out
as a dashboard: a sidebar, a strip of headline figures, then a grid of panels with one view each.
Leakage is the main measure, and it has the one color ramp. Arb value in dollars has the overprint
purple. Everything else is ink on ground.

The code is plain CSS, no framework. `web/src/app/globals.css` holds the theme and what every page
shares (sidebar, page head, window switch, figures strip, panels, tables, token cell, tooltip,
footer). Each page has its own stylesheet beside it, scoped under a `.pg-<name>` wrapper. Charts are
hand-written: SVG drawn in the browser from measured widths (`web/src/components/svg.ts`), or plain
HTML bars where nothing needs measuring.

## Colors

The Survey Plate has a dark and a light theme. An inline head script sets `data-theme` on `<html>`
before paint, from the stored choice (`localStorage["atlas-theme"]`) or the system setting; the
switch at the foot of the sidebar flips it.

| Token | Dark | Light | Role |
| --- | --- | --- | --- |
| `--ground` | `#14110d` | `#e9eeea` | Page background |
| `--plate` | `#1a1712` | `#f7faf8` | Panels, inputs, the window switch |
| `--raised` | `#25211b` | `#fcfefd` | Pressed segment, tooltips, current page |
| `--rule` | `#37322c` | `#cdd2ce` | Hairlines, table rules, plate border |
| `--rule-strong` | `#524c44` | `#a1a6a1` | Control borders, axis ticks, corner crosses |
| `--ink` | `#f0ebde` | `#241e17` | Text, figures |
| `--ink-2` | `#cdc7b9` | `#453f37` | Secondary text |
| `--ink-muted` | `#aba497` | `#625d55` | Captions, axes, notes |
| `--accent` | `#90bce9` | `#205f9f` | Links, focus, selection, the active view |
| `--fail` | `#f2a999` | `#ac3225` | Input errors |
| `--qty` | `#bab3a5` | `#57524a` | Quantities that are neither leakage nor arb value: volume, counts |
| `--arb` | `#d083cb` | `#7f2c76` | Arb value in dollars; in a split, the part the chart is about (back-runs) |
| `--arb-soft` | `#8a5586` | `#b376ad` | The rest of that arb value |
| `--veil` | ink at 6% | ink at 6% | Hover fills, empty bar tracks |

### Leakage strata

The only color ramp, ordinal, sand to rust at night and ochre to oxide on paper. Deeper and more
saturated means more leakage. The same steps draw map dots, swatches, bars and the series columns.
`bandVar(b)` in `svg.ts` maps a band (-1 to 4) to its variable.

| Token | Dark | Light | Stratum, USD per $1,000 |
| --- | --- | --- | --- |
| `--s0` | `#847f78` | `#847f78` | No arb recorded |
| `--s1` | `#edd6ad` | `#af8842` | Under $0.01 |
| `--s2` | `#eab978` | `#a66c11` | $0.01 to $0.10 |
| `--s3` | `#e89847` | `#995100` | $0.10 to $1 |
| `--s4` | `#df772a` | `#873800` | $1 to $10 |
| `--s5` | `#ce5914` | `#6f2300` | $10 and up |

### Arb value

Survey sheets print their revisions over the engraving in purple; here that overprint is dollars of
arb value. `--arb` and `--arb-soft` are one hue in two steps, a whole and its secondary part. Against
the plate they hold 6.6:1 and 3.2:1 at night, 7.9:1 and 3.3:1 by day. They stay apart from the
strata, `--qty` and the accent in normal vision and under simulated protanopia and deuteranopia; the
closest pair, `--arb` and the accent, is never in one chart, since the accent marks no data.

### Named rules

- **Accent is for action.** Survey blue marks only what responds: links, focus rings, selection,
  the current page's icon, a sorted column's arrow. Never a data mark.
- **One ramp, one meaning.** A stratum color always means a leakage class, the purple always
  means arb value. Volume, shares of it, route lengths and every other quantity use `--qty`, a neutral lighter (dark) or darker (light) than
  `--s0`, so it never reads as "no arb recorded".
- **Color is never alone.** Every stratum and both arb parts have their names in a key, and the
  figure itself is printed beside the bar or in the chart's reading line.

## Typography

Three families, all from `next/font/google` (`web/src/app/fonts.ts`): **Barlow Condensed** (500,
600, 700) for display and figures, **Barlow** (400, 500, 600) for text, **Red Hat Mono** for
addresses, signatures and API field names.

| Role | Family | Size / weight |
| --- | --- | --- |
| Page title | Barlow Condensed | `clamp(2rem, 1.6rem + 1.2vw, 2.625rem)` / 700 |
| Panel title | Barlow Condensed | 1.375rem / 600 |
| Methodology section | Barlow Condensed | 1.875rem / 600 |
| Big reading (token leakage) | Barlow Condensed | display size / 700 |
| Key figure | Barlow Condensed | 1.875rem / 600, tabular |
| Body | Barlow | 0.9375rem / 400, line height 1.5 |
| Notes, captions, axes | Barlow | 0.8125rem, `--ink-muted` |
| Identifier | Red Hat Mono | 0.75rem |

### Named rules

- **Figures are tabular.** Every column of numbers sets `font-variant-numeric: tabular-nums`.
- **Barlow is narrow.** `--measure: 60ch` renders about 78 characters a line; prose caps there.
- **Exact on demand.** A compact figure (`$25.1K`) carries the exact one (`$25,131.43`) in its
  `title`; tables and equations print exact values.
- **Headings balance, prose is pretty.** `text-wrap: balance` on headings, `pretty` on paragraphs.

## Layout

- **Shell**: a sticky 224px sidebar, and beside it a top bar with the mint search over the page. The
  page content is capped at `--page: 1480px` with `--gutter: clamp(16px, 3.2vw, 40px)`.
- **Page order**: page head (title and period on the left, window switch on the right), the figures
  strip, then the panel grid, then the footer with the sources.
- **Panel grid** (`.panels`): 12 columns, 20px gaps. Panels take 4, 5, 6, 7, 8 or 12 (`.span-n`). A
  pair that shares a row adds up to 12 and stretches to one height; `.panel-foot` sits at the bottom.
- The methodology is a document: a sticky contents rail (`--rail: 196px`) and the article at
  `--measure`.
- Breakpoints: at 1100px the panels of 5 to 8 columns take the full row, those of 4 pair up, and the
  figures strip wraps to 3 columns. At 1000px the sidebar becomes a strip with a Menu button. At
  720px everything is one column, the figures strip has 2, and the preview tables on the home page
  become cards. The token and scheduler tables become stacked cards at 860px, the pools table at
  720px of its own width.
- Touch: controls are 44px, the window switch included. A tap or a sideways drag reads a chart, and a
  vertical swipe scrolls the page. On the leakage map and the treemap the first tap shows the figures
  and the second opens the token or the pool.

## Elevation & Depth

Flat. Depth comes from the ground/plate/raised steps and hairline rules, not shadows. Only what
floats over content casts one: chart tooltips (`0 12px 32px var(--shadow)`) and the mint search
error (`0 8px 24px var(--shadow)`).

## Shapes

Square-cornered and engraved: panels and segments at 2px, inputs and buttons at 3px, the window
switch at 4px. Bars are square at their base and rounded (3px) at their data end. Logos are round.
The methodology's figures keep registration crosses at their corners (`Plate.tsx`), 11px, in
`--rule-strong`; panels do not, since a grid of them would turn the crosses into noise.

## Components

- **Panel** (`components/Panel.tsx`): one view on its own surface. Its head has a title that names
  what is measured, one muted line that says how, and an optional action: a control for this panel
  only, or a link to the page that has the whole view (`.more`).
- **Figures strip** (`components/KpiStrip.tsx`): 3 to 6 headline figures in one bordered row divided
  by hairlines. Label, figure, then a small line with the exact amount or what it is a share of.
- **Page head** (`components/PageHead.tsx`, `Period` in `Controls.tsx`): the title, the period line,
  the partial note in words ("covers 7 days 11 hours of the 30 days (25%)"), and a polite live region
  that announces a window change.
- **Window switch** (`WindowSeg.tsx`): four buttons in a segment (1h, 24h, 7d, 30d), the current one
  pressed. It writes `?window=` (absent for 24h) with `router.replace`, so a link opens the same
  window; the pressed state is optimistic.
- **Sidebar** (`_shell/SiteNav.tsx`): the mark (strata bars), the pages in four groups (Market,
  Arbitrage, Network, About), the dark theme switch and the credits. The current page has a raised
  fill and an accent icon. Every link keeps the chosen window. On a narrow screen the Menu button
  opens the rest under the strip; Escape closes it and returns focus to the button.
- **Mint search** (`MintSearch` in `SiteNav.tsx`): validates base58 on submit and opens
  `/token/<mint>` in the current window.
- **Table** (`.tbl`): figures to the right and tabular, text (`.l`) to the left, hairline rows;
  `.tbl-wrap` scrolls one that is wider than its panel.
- **Key** (`.keys`): swatch and name for each color a chart uses.
- **Token cell** (`_shell/TokenCell.tsx`, `Logo.tsx`): logo, name and "SYM · short mint" in mono.
  Without a CoinGecko logo, or when it fails, a monogram in ink, ringed in the token's stratum color. A token
  CoinGecko does not list says so instead of a symbol. A mint with the name and symbol of a listed
  coin carries "Name is on CoinGecko, mint is not · N holders" with the info icon. It
  states that fact only, never that the token is not genuine.
- **Leakage bar**: a log track from $0.00001 to $100 per $1,000, broken at each stratum edge, the
  bar in the token's stratum color, the figure printed beside it.
- **Leakage map** (`_home/LeakageMap.tsx`): log volume against log leakage, one dot per token, the
  no-arb tokens in a strip under the plot. Labels name only tokens with a CoinGecko coin. They
  are measured as rendered and placed where they clear the plot edges, every landmark dot and every
  earlier label; a label that fits nowhere is dropped, never overlapped. From 820px the strata
  legend has a gutter beside the plot; under that it goes below it.
- **Ring** (in `LeakageMap.tsx`): when an arb lands in the feed, a ring in `--arb` opens from its
  token's dot and fades: 32px in 800ms, 60px in 1.2s from $1, 96px in 1.6s from $10, with a thicker
  line from $1. A token that is not on the map gets none. Rings are HTML over the SVG, moved by
  transform and opacity only, so the thousands of dots are not painted again. With reduced motion the
  ring stands still for 1.2s.
- **Arb feed** (`_home/ArbFeed.tsx`, player in `lib/feed.ts`): beside the map and as tall as it; below
  it under 1360px, with a fixed list height. A row reads token, the trade before the arb and how
  many transactions later it landed (back-runs only), route, profit, transaction link. Profit is `--ink-2` at 1rem / 500
  under $1, `--arb` at 1.375rem / 600 from $1, and 1.75rem / 700 on a veiled row from $10. The bar over
  the list says "Live", "Stopped" or "Replay" in words, with the age of the last block or the time being
  played, and has the Pause button. New rows push the list down by transform in 260ms, or appear in
  place with reduced motion. Pointing at the list or moving into it with Tab holds it still, and only
  then does it scroll. At most 30 rows, no live region.
- **Arb value bars** (`_home/ArbBars.tsx`): one stacked bar per bucket (neighboring
  buckets are added up past 96 bars), back-runs at the base in
  `--arb`, the rest in `--arb-soft`. The line over the chart is both key and reading: the window's
  totals, or the bucket under the pointer or picked with the arrow keys.
- **Home previews** (`_home/previews.tsx`): the first rows of the apps, arbs, pools and token views,
  each with a link to its page.
- **Series chart** (`token/[mint]/SeriesChart.tsx`): three bands on one time axis. CoinGecko price
  candles on a log price scale on top, then arb value per bucket in `--arb`, then non-wash volume in
  `--qty`. Hover, tap or the arrow keys read out a moment, its candle and its bucket; the same
  figures are in tables under disclosures.
- **Strata ruler** (`token/[mint]/Ruler.tsx`): the five strata on a log scale, this token marked
  above, the median arbitraged token below.
- **Scheduler chart** (`schedulers/SchedulerChart.tsx`): rate per 1,000 leader slots as a dot plot
  with the all-client rate as a reference line, and slot share against arb share as a dumbbell.
- **Notice** (`_shell/NotConnected.tsx`): what a view says when its data did not arrive: which
  source, why, and that no figure is shown until a real one exists. Never sample numbers.
- **Copy button** (`CopyButton.tsx`): icon button beside an address; turns into a check for 1.6s.
- **Share table** (`arbs/parts.tsx`): two shares of the same rows set back to back, the plain
  quantity in `--qty` to the left and arb value in `--arb` to the right, with both figures printed.
- **Opening row** (`searchers/OpenRow.tsx`): a table row with a Details button that opens a second row
  under it. The button states whether it is open; the rest of the row stays plain text and links.
- **Arb path** (`arb/[slot]/[signature]/page.tsx`): the swaps of one arb in order, each with what it gave
  and got, DEX and pool, from the starting token back to it.
- **Download CSV** (`CsvButton.tsx`): beside the table it saves. The file holds every row the page has,
  at full precision, whatever the table shows.
- **Pager** (`components/Pager.tsx`, under the token and validator lists): Previous, first, last and the pages around the current
  one; phones keep Previous, the current page and Next.

## Patterns

- **The URL is the state.** Window, list sort, filter and page live in the query string; every
  view can be linked as it is seen.
- **Honest absence.** A view without data shows the notice; a list filter with no match says so
  and offers "Clear filters"; a token CoinGecko does not list shows its mint.
- **Sources on every page.** The footer names the source of each figure, the window with its
  slots, and the CoinGecko date.

## Do's and Don'ts

### Do

- Put every figure on a panel, with its source in the footer.
- Use `--s0` to `--s5` only for leakage classes, and say the class in words too.
- Use `--arb` and `--arb-soft` only for arb value.
- Say in a title or hint what is measured, and let the chart carry the finding.
- Keep the window in the URL and mark a partial window in words.
- Measure SVG labels before placing them, and drop what cannot fit.
- Keep motion to state changes: hover fills and reveals at 120ms. Only the arb feed and its rings move
  on their own: each move is an arb that landed, and the feed has a Pause button.

### Don't

- Don't use the accent on data, or a stratum color on anything that is not leakage.
- Don't round a figure without the exact value one hover away.
- Don't add shadows to static surfaces.
- Don't fill a missing answer with sample numbers.
- Don't write a finding as a sentence in the interface, and don't guess who runs a
  searcher's address.
