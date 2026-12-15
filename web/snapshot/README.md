# Snapshots

Saved answers of the Long Tail MEV Atlas API and of CoinGecko that let the Atlas
run with `DATA_SOURCE=snapshot` (the default) and no API keys. `src/lib/data.ts` reads them.

## Regenerate

```bash
ATLAS_API_URL=http://127.0.0.1:8080 [ATLAS_API_KEY=...] npm run snapshot
```

`scripts/snapshot.mts` rewrites every JSON file here from the running API and from CoinGecko
(`COINGECKO_API_KEY` and `COINGECKO_API_PLAN` from the environment or `.env.local`). It waits out
`429` and `503` answers (the API answers `503` while it classifies tokens), checks that a ranking's
pages all come from the same `as_of` slot, and that the arb feed ends at that slot too (so it needs an
API whose data does not move while it runs), writes the new set to `snapshot.tmp/` and swaps it in
only when every request succeeded. It needs Node 23.6 or newer, which runs TypeScript directly.

## Files

Every Atlas API file is the body of one `200` answer, saved verbatim, with the shapes of
`../../api/openapi.yaml`. `<window>` is `1h`, `24h`, `7d` or `30d`; `<mint>` is the base58 mint.

| File | Source | Read by |
| --- | --- | --- |
| `meta.json` | `GET /meta` | home, methodology |
| `tokens-<window>.json` | Every page of `GET /tokens?window=<window>&limit=100`, as a JSON array of the page bodies in order | home, all tokens, token page (rank), methodology |
| `arbs-feed.json` | `GET /arbs/feed?limit=2000` | home (the arb feed's replay) |
| `landing-<window>.json` | `GET /arbs/landing?window=<window>` | how arbs land |
| `searchers-<window>.json` | `GET /searchers?window=<window>` | searchers |
| `validators-<window>.json` | `GET /validators?window=<window>` | validators, arb page |
| `arb-details.json` | `GET /arbs/<slot>/<signature>` for every arb of the four `arbs-<window>.json`, as a JSON array of the bodies | arb page |
| `schedulers-<window>.json` | `GET /schedulers?window=<window>` | schedulers, methodology |
| `tokens-<mint>-<window>.json` | `GET /tokens/<mint>?window=<window>` | token page |
| `tokens-<mint>-series-<window>.json` | `GET /tokens/<mint>/series?window=<window>` | token page, methodology |
| `tokens-<mint>-arbs.json` | `GET /tokens/<mint>/arbs?limit=25` | token page, methodology |
| `coingecko-ohlcv-<mint>-<window>.json` | CoinGecko `GET /onchain/networks/solana/tokens/<mint>/ohlcv/<timeframe>`, the answer body verbatim, its `404` body included for a token CoinGecko does not track. Candles of 1 minute (`1h`), 15 minutes (`24h`), 1 hour (`7d`) or 4 hours (`30d`), ending with the last whole one before the window's `end_time` (`src/lib/candles.ts`) | token page (price) |
| `coingecko-info-<mint>.json` | CoinGecko `GET /onchain/networks/solana/tokens/<mint>/info`, the answer body verbatim | token page (holders, launchpad) |
| `coingecko-pools.json` | CoinGecko `GET /onchain/networks/solana/pools/multi/<pools>` for every pool the markets files and the arb paths list and the ten largest of each token page, 30 per call, in the shape of `coingecko-tokens.json` | pools, token page (pool names and liquidity) |
| `coingecko-tokens.json` | CoinGecko `GET /onchain/networks/solana/tokens/multi/<mints>` for every ranked mint and every mint the apps, arbs, arb paths, searchers, markets and feed files list, 30 per call: `{ "fetched_at": "<ISO time>", "answers": [<each answer body, verbatim>] }` | names, symbols, logos and market data everywhere |

Token pages are saved for the tokens the home page names in any window: the ten leakiest, the ten
most taken from, and the three largest by volume (`pageMints` in `src/lib/atlas.ts`). A token
without saved files is listed without a link, and its `/token/<mint>` URL says no snapshot holds
its figures.

Every file here must be a real answer. Never commit the contract's synthetic examples, sample,
invented or hand-edited figures: a fabricated result disqualifies the hackathon entry. The
CoinGecko file holds CoinGecko's answers only, never the API key.
