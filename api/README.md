# Long Tail MEV Atlas API

A public, read-only HTTP API that measures how much atomic arbitrage takes from each long-tail
Solana token, per dollar of non-wash volume. Arbs and same-pool wash trades are classified
block by block for the whole chain, and the API serves precomputed aggregates of them. The Long Tail MEV
Atlas front end is one client; anyone else can call it too.

[`openapi.yaml`](openapi.yaml) (OpenAPI 3.1) is the contract and the single source of truth: `crates/api`
implements it and the front end generates its TypeScript types from it. Every field's unit, window
and computation is described there.

Base path: `/public/v1`.

| Endpoint | Returns |
| --- | --- |
| `GET /meta` | Windows and their volume floors, bucket size, newest slot, oldest data covered, long-tail rule |
| `GET /tokens?window=&sort=&limit=&cursor=` | Ranking of long-tail tokens at or above the volume floor |
| `GET /tokens/{mint}?window=` | One token's summary, its long-tail classification and its pools |
| `GET /tokens/{mint}/series?window=` | One token's metrics per bucket |
| `GET /tokens/{mint}/arbs?limit=` | One token's latest arbs (at most 50) |
| `GET /schedulers?window=` | Long-tail arb value per block scheduler client |
| `GET /apps?window=` | Long-tail volume and back-run value per trading app |
| `GET /arbs?window=&limit=` | The window's largest arbs (at most 100) |
| `GET /arbs/feed?cursor=&limit=` | The arbs of the last 20 minutes as they land, each with the trade it back-ran |
| `GET /arbs/summary?window=` | Totals, time series, arb sizes, back-run distances, the largest searchers, and how much of all arb value is long tail |
| `GET /arbs/landing?window=` | The same arbs with and without a recorded Jito tip, over time, by size and by distance, and the share of the profit their costs took |
| `GET /arbs/{slot}/{signature}` | One long-tail arb swap by swap: amounts, pools, costs, searcher, leader and the trade it followed |
| `GET /searchers?window=` | The 100 largest searchers with their program, tokens and DEXes, and the 50 largest programs |
| `GET /validators?window=` | Long-tail arb value per block leader, with its name, client, place and stake |
| `GET /markets?window=` | Pools and DEX pairs with the most arb value |

## The metric

Leakage rate is `arb_value_usd / volume_usd * 1000`: the dollars arbitrageurs took per $1,000
traded in the token. Volume counts only successful swap legs with exactly one base-mint side (SOL,
USDC, USDT, USD1, USDS) and a base-side amount above 0, and excludes same-pool round trips (wash
volume, reported separately). SOL converts to USD at the stored SOL price stamps: an arb's own stamp for
its profit, the mean of a bucket's block stamps for volume. An arb counts toward the
non-base mint with the largest gross flow in it (sum of absolute balance changes across all owners); arbs that only cycle base mints are excluded.

The ranking only lists tokens whose non-wash volume reaches the window's floor: $10,000 per 24
hours, prorated by window length ($417 for 1h, $70,000 for 7d, $300,000 for 30d). `/meta` and each
`/tokens` response state the floor in force.

## Which tokens are long tail

A token is long tail unless CoinGecko ties its mint to a major coin: a stablecoin, a wrapped or
bridged asset from another chain (cbBTC, Wormhole WETH and WBTC, bridged ZEC and HYPE), a token
backed by another crypto asset (zBTC), a liquid staking token (jitoSOL, mSOL), a tokenized stock or
fund, or one of the top 200 coins by market cap. The top 200 counts either CoinGecko ranking: the
default one leaves out rehypothecated coins, which are backed by coins it already counts (JLP), and
the other includes them. A mint CoinGecko has no coin for is long tail, except 24 mints listed one by
one in `crates/api/src/longtail.rs`: 21 tokenized stocks and funds of Backpack Securities, which carry
the issuer's on-chain freeze authority, and 3 wrapped coins (NEAR, Monero, Cardano). They are
listed by address and never matched by name, since memecoins and fakes use the same names. Base mints
are not tokens at all.

The server asks CoinGecko's on-chain token data for the coin id behind each mint (50 mints per
call, once per mint) and checks the id against the top 200 coins by market cap and the members of
the CoinGecko categories listed in `/meta`, refetched daily: stablecoins, wrapped and bridged
tokens, crypto-backed tokens, liquid staking, and tokenized stocks and funds. A coin that exists on
several chains is also `wrapped` when CoinGecko's `asset_platform_id` for it is not Solana.

- `/tokens` lists only long-tail tokens; `total` and paging count only them.
- `/schedulers`, `/validators`, `/apps`, `/arbs`, `/searchers` and `/markets` count only arbs whose
  token is long tail, every arb token in the window classified, with no volume floor.
- `/tokens/{mint}` answers for any non-base token and says in `classification` whether it is
  long tail and why not, with its CoinGecko coin id.
- `/meta` `long_tail` gives the top-N cut, the categories with their reasons, and when the lists
  in use were fetched.

Until the first classification after a start, `/tokens` and `/schedulers` answer `503
unavailable`. When CoinGecko fails later, the API keeps the lists it has; a token it could not
classify yet stays out of the ranking and the scheduler figures until it can.

## What the arb endpoints can and cannot say

- **Tips**: only payments to Jito's tip accounts are recorded. An arb under `untipped` has no
  recorded Jito tip; it may have paid another landing service. Costs are the base fee, the priority
  fee and the Jito tip.
- **Programs**: `program` is `null` when an arb has no program of its own recorded, mostly because
  its transaction called a public router (Jupiter, OKX DEX, DFlow, Titan) or the DEXes directly.
- **Validators**: an arb's value is what the searcher made from the pools in that leader's block, not
  money the validator received. Place and stake are the newest recorded ones. The name is what the
  validator publishes about itself on chain (validator info), signed by its identity and checked by
  nobody. The API reads the names once a day from a Solana RPC node (`ATLAS_API_SOLANA_RPC_URL`,
  Solana's public one by default); when that fails they are `null`.

## How `window` resolves

`window` is one of `1h`, `24h`, `7d`, `30d` (default `24h`), measured in wall-clock time.

The data is stored in buckets of a fixed number of slots (`bucket_slots` in `/meta`). Slot time varies,
so a bucket's duration varies too. For each request the server:

1. takes "now" as the block time of the newest slot it has (`as_of`);
2. selects the whole buckets whose start block time falls in `[now - window, now]`;
3. includes the newest bucket, still filling, up to `as_of`.

Every windowed response carries a `window` object with what was actually covered: first and last
slot, start and end time, and `covered_seconds`. Because only whole buckets count, the covered span
is usually a little under the nominal window. `partial: true` means history does not reach back
far enough to fill the window (for example `30d` before 30 days of data exist).

`/tokens/{mint}/arbs` takes no window: it returns the latest arbs in retained history. Neither does
`/arbs/{slot}/{signature}`, which finds any arb in it. `/arbs/feed` takes none either: it covers the 20 minutes before its own `as_of`, which can be newer than the
other endpoints'.

## Auth

Keys are optional. Send one in the `X-API-Key` header for a higher limit. An unknown key is
rejected with `401 invalid_api_key`, not downgraded to keyless.

## Limits

| Caller | Requests per minute |
| --- | --- |
| No key | 30, per client IP |
| API key | 300, per key |
| Atlas key | 3,000 |

Every response carries `X-RateLimit-Limit` and `X-RateLimit-Remaining`. Over the limit, the API
answers `429 rate_limited` with `Retry-After` in seconds.

Responses are cached aggregates: they carry `Cache-Control: public, max-age=<seconds>` and `Age`.
Poll no faster than `max-age`.

Parameters are validated against fixed enums and bounds before anything else runs; no query
parameter reaches SQL. A `{mint}` must be base58 and decode to exactly 32 bytes.

## Encodings

- USD amounts, rates and shares: JSON numbers rounded to 2 decimal places.
- Atomic token amounts: decimal strings, since they can exceed 2^53.
- Mints, pools, signatures and wallets: base58 strings.
- Times: ISO-8601 UTC, second precision.

## Errors

Every error has one shape:

```json
{ "error": { "code": "invalid_window", "message": "window must be one of 1h, 24h, 7d, 30d" } }
```

| Status | `code` |
| --- | --- |
| 400 | `invalid_window`, `invalid_mint`, `invalid_parameter` |
| 401 | `invalid_api_key` |
| 404 | `unknown_token` (no recorded activity for the mint, or a base mint), `unknown_arb` (no recorded long-tail arb with this slot and signature) |
| 429 | `rate_limited` |
| 500 | `internal` |
| 503 | `unavailable` (with `Retry-After`) |

Match on `code`; `message` wording may change.

## Not in this API

Market cap, categories, pool liquidity and OHLCV come from CoinGecko. The Atlas front end merges
them; this API does not serve them, apart from the coin id and the long-tail reason above.

## Checking the contract

```sh
npx @redocly/cli lint api/openapi.yaml
```
