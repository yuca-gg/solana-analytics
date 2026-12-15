# Long Tail MEV Atlas, web app

Next.js (App Router) app for the Atlas: how many dollars arbitrageurs take from each long-tail Solana
token per $1,000 of its non-wash volume.

## Run it

```bash
npm install
npm run dev        # http://localhost:3000
```

By default the app runs in snapshot mode (`DATA_SOURCE=snapshot`): it reads the saved answers in
`snapshot/` and needs no API keys. A view whose answer is not saved says so and
shows no figures.

For live data, copy `.env.example` to `.env.local`, set `DATA_SOURCE=live` and `ATLAS_API_URL`, and
optionally `ATLAS_API_KEY` and `COINGECKO_API_KEY`. `.env.local` is gitignored; never commit a key.
Keys are read on the server only.

## Refresh the snapshot

```bash
ATLAS_API_URL=http://127.0.0.1:8080 npm run snapshot
```

Regenerates every file in `snapshot/` from a running API (and CoinGecko, with `COINGECKO_API_KEY`
from `.env.local`). See `snapshot/README.md`. Needs Node 23.6 or newer, which runs the TypeScript
script directly.

## API types

`src/lib/api.d.ts` is generated from the contract, `../api/openapi.yaml`. After the contract changes:

```bash
npm run api:types
```

## Checks

```bash
npm run typecheck  # tsc --noEmit
npm test           # vitest
npm run build
```

## Layout

- `src/app/`: one folder per route, each with its page, its client parts and its stylesheet; the
  site header, ranking helpers and the "not connected" notice in `_shell/`; the home map and top
  ten in `_home/`. `globals.css` holds the theme and what the pages share (see `../DESIGN.md`).
- `src/components/`: the shared building blocks (plate, window switch, logo, copy button, footer)
  and the SVG helpers the charts use.
- `src/lib/`: the data layer, server only: data source switch, snapshot reader, the typed Atlas
  API client and loaders, the CoinGecko client; and `atlas.ts`, the pure ranking math
  (strata, medians, top lists) the pages and the snapshot script share; and `feed.ts`, the arb
  feed's player (pace, pause, loop, and the rule for when it may say "Live").
- `src/app/api/arb-feed/`: the one route the browser asks, every 2 seconds in live mode, for the
  home page's arb feed.
- `scripts/snapshot.mts`: `npm run snapshot`.
- `src/proxy.ts`: answers 404 for a `/token/<mint>` path that is not a Solana address.
- `snapshot/`: saved API answers; see its README.
