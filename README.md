# Long Tail MEV Atlas

**How many dollars arbitrageurs take from each long-tail Solana token, per $1,000 traded in it.**

The Atlas is Yuca's entry in the CoinGecko and Superteam "Long Tail"
hackathon, Analytics track. Every swap in a small token moves its price away from the other pools
that trade it, and a bot closes the gap for a profit. The Atlas adds up that profit for every
long-tail token, and shows where it comes from: which pools and DEXes, which trading apps' order
flow, which block schedulers, and how fast the bots react.

In the seven days to 8 December 2026, bots took **$326,064** from long-tail tokens in 3.3 million
arbs: 45% of all the arb value recorded on Solana that week. Back-runs, which follow someone's
trade, made 62% of the $326,064, and over two thirds of that went to bots that landed in the very
next transaction. Ten of the 1,186 wallets behind these arbs took 67%, and 87% of the value
came from arbs with no recorded Jito tip.

![The overview: each arb enters the feed and rings its token on the map](docs/screenshots/overview.gif)

## What is in it

| Page | What it shows |
| --- | --- |
| Overview | A map of every long-tail token by volume and leakage, a feed of arbs as they land, and a preview of the other pages |
| Tokens | Leakage by type of token (memecoins, AI, launchpad tokens and so on), and the full ranking, searchable, by type, leakage, arb value or volume |
| Token | Price candles above arb value and volume on one time axis, pools, routes and latest arbs |
| Arbs | The long tail's share of all arb value, value over time, size of the arbs, the 100 largest arbs |
| One arb | Opens from the largest arbs: each swap with its pool and amounts, what the arb paid, and the trade it followed |
| How arbs land | Arbs with and without a recorded Jito tip, what they paid to land, and how soon back-runs land |
| Searchers | The 100 largest searchers by address, with the program, tokens and DEXes of each, how concentrated they are, and the on-chain programs behind the arbs |
| Apps | Each trading app's share of volume against its share of back-run value |
| Pools & DEXes | A treemap of the pools where arbs happen, and which DEX arbs buy and sell on |
| Schedulers | Arb value by the block scheduler that packed it |
| Validators | Arb value by the validator that led the block, with its client, place, stake and rate per 1,000 leader slots |
| Methodology | Every definition, rule and limit, in plain words |

![A token's CoinGecko type, market data and price candles, above its arb value and volume](docs/screenshots/token.png)

![The long tail's share of all arb value by class of token, above arb value over time](docs/screenshots/arbs.png)

![How arbs land: most arbs record a Jito tip, and most of the value comes from arbs that don't](docs/screenshots/landing.png)

The main tables have a **Download CSV** button, which saves every row the page has.

**Leakage** is `arb value / non-wash volume x 1,000`. Same-pool round trips (wash trades) don't count
as volume. The numbers are gross: they don't subtract what the bots paid in fees and tips.

**The feed** shows each arb with the trade it followed, and rings its token on the map. Without a live
database it replays the last 20 minutes of the snapshot (8 December 2026), in the order they happened,
and says "Replay". Connected to one, it follows the chain a few seconds behind and says "Live".

## Run it

You need Node 22.12 or newer, and nothing else: no API key and no database. The app reads a
snapshot saved in the repo, `web/snapshot/`, which holds the live API's answers as of 8 December
2026, 18:22 UTC, CoinGecko data included. Every page, search and sort works on it.

A static copy of the same snapshot runs at https://yuca-gg.github.io/solana-analytics/. It has no
server behind it, so the token list there has no name search, no sorting within a type and only its
first page. Run the app as below for all of it.

```sh
cd web
npm install
npm run dev     # http://localhost:3000
```

The live version needs two things the repo cannot ship: our internal database of decoded Solana
blocks, swaps and arbs, which is not public, and a CoinGecko Pro key. The steps below are for
anyone who loads that data into their own ClickHouse. `web/.env.example` and
`crates/api/.env.example` list every setting, with placeholders only.

1. **Load the data.** The API reads a ClickHouse database, `atlas` by default, that holds four source
   tables (`blocks`, `swaps`, `arbs`, `validator_snapshots`). Create the Atlas' own tables
   with `crates/api/clickhouse/rollups.sql` (per token) and `crates/api/clickhouse/apps.sql` (per
   app). `readonly_user.sql` creates a read-only user for the API.
2. **Start the API** with a CoinGecko Pro key. It answers `503` until the long-tail classification
   has loaded.

   ```sh
   ATLAS_API_CH_URL=http://127.0.0.1:8123 ATLAS_API_COINGECKO_KEY=<key> \
     cargo run --release -p solana-analytics-api
   curl -s http://127.0.0.1:8080/public/v1/meta
   ```
3. **Start the app in live mode.** Copy `web/.env.example` to `web/.env.local`, set
   `DATA_SOURCE=live`, `ATLAS_API_URL=http://127.0.0.1:8080` and `COINGECKO_API_KEY`, and run
   `npm run dev`. `npm run snapshot` saves the API's answers as the new snapshot. For the live feed,
   set `ATLAS_API_CH_FEED_DATABASE` on the API to a database that receives new blocks.

## Check an arb yourself

`solana-arbs` reads a Solana transaction or a whole block and says what its swaps are: an arb with its
profit, a wash trade, or neither. You need Rust; `rustup` picks the version in
`rust-toolchain.toml`. It needs no key.

```sh
cargo run --release -p solana-analytics-cli -- examples/back-run.json   # saved, no network
cargo run --release -p solana-analytics-cli -- <signature or slot>      # from the public RPC
```

[`examples/`](examples/README.md) has six mainnet transactions: arbs over two and three pools, a trade
and the arb that followed it, a wash trade, and one that looks like an arb but isn't. Every arb on the
Arbs page and in the feed links to its transaction, so you can try any of them.

## How the CoinGecko API is used

The Atlas does not work without it: CoinGecko decides which tokens are in the Atlas, and gives the
price that arbs are compared with. Keys are read on the server only.

| Endpoint | Used for |
| --- | --- |
| `/onchain/networks/solana/tokens/multi/{addresses}` | The CoinGecko coin behind each mint, whether it came from a launchpad, and the price, market cap and liquidity on a token's page |
| `/coins/markets` | The top 200 coins by market cap (with and without rehypothecated coins such as JLP), and the members of the categories that are not long tail (stablecoins, wrapped and bridged assets, liquid staking, tokenized stocks and others) and of those that give a token its type (memes, AI, DeFi, DePIN, gaming, NFT, real-world assets) |
| `/coins/list` | Which coins exist on several chains, and whether a listed coin has the same name and symbol as a mint CoinGecko doesn't list |
| `/coins/{id}` | The home chain of a coin that exists on several, to leave out bridged versions |
| `/onchain/networks/solana/tokens/{address}/ohlcv/{timeframe}` | The price candles on a token's page, and the measure of how much arb value falls when the price moves most |
| `/onchain/networks/solana/tokens/{address}/info` | Holder counts, the share of the ten largest accounts, and when a token left its launchpad |
| `/onchain/networks/solana/pools/multi/{addresses}` | Each pool's name and liquidity |

Token names, symbols and logos also come from CoinGecko, and pool links open GeckoTerminal. Price
data by [CoinGecko](https://www.coingecko.com).

## How Solana is used

Every figure comes from Solana mainnet blocks. An arb is a single transaction whose swaps form a
cycle: it ends with more of a token than it started with. The detection reads each transaction's
instructions and token balances, for every transaction in the block. On top of that the Atlas reads:

- the position in the block, to tell how many transactions after a trade its back-run landed;
- the fee wallets paid in a transaction, to tell which trading app sent it;
- the pools and DEX programs each swap went through;
- the slot leader and the client it runs, to group blocks by scheduler and validator;
- network fees and Jito tips, for what the arbs paid to land.

`crates/arb` is an open implementation of this detection, written for this repository. The Atlas'
figures come from our internal database, described below, which is filled by its own detection.
`crates/arb` is there so that anyone can check them against the chain. On 108 blocks from 2 to 14
December that it had never been run on, it found 315 of the 316 arbs in that database, with the same
profit on all 315, and three of under $0.001 that the database did not count.

## What was built for the hackathon

All the code in this repository was written from 1 December 2026 on: the detection library, the
command-line checker, the per-token and per-app tables, the API, the web app and the metric itself.

The raw data was not. It comes from Yuca's internal database, which existed before the hackathon. It
supplies the decoded blocks, swaps and arbs, and which transactions paid a trading app. It is not
part of this repository, so a live setup needs your own source for those tables. The snapshot in
`web/snapshot/` holds the Atlas' real results and needs none of this.

## Limits

- The data ends on 8 December 2026, 18:22 UTC, and covers about seven and a half days. The 30-day
  view is marked as partial.
- An app is recognized by the fee wallet it was paid through, so a trade without a fee is not
  attributed.
- Only network fees and Jito tips are recorded as costs. Tips sent to other accounts are not seen.

The Methodology page has the rest.

## Repository

- [`web/`](web/README.md): the Atlas, a Next.js app, with its data in `web/snapshot/`.
- [`api/`](api/README.md): the API contract (OpenAPI) and how it is computed.
- `crates/api`: the API server, in Rust, and the SQL for its ClickHouse tables.
- `crates/arb`: the arbitrage and wash-trade detection library.
- `crates/cli`: `solana-arbs`, which runs it on a transaction, a block or a saved file.
- [`examples/`](examples/README.md): six mainnet transactions to run it on.

Checks: `cargo test` at the root; `npm run typecheck`, `npm test` and `npm run build` in `web/`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
