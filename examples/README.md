# Examples

Six mainnet transactions, saved as the public RPC returned them from `getTransaction`
(`encoding: "json"`). They need no network and no key. Run any of them from the repository root:

```sh
cargo run --release -p solana-analytics-cli -- examples/two-leg-arb.json
```

```text
Transaction 3t1XwixqSpcU7UydMQhBfxfGB6R6WBEj9GjQ8TE8QZ9VfWn9mMtt27bDJKZvjeVm9ZtMLRPVnRDsLktRUchaWE2V
Arbitrage
Profit  0.000170968 SOL, before network fee and tips
Token   3yEaiiDXzAsvSkEpoksMH6UPMhoMym1bwDTfqyd4pump
Swaps
  1  pumpswap        0.036092035 SOL -> 1652.049014 3yEa..pump
  2  orca-whirlpool  1652.049014 3yEa..pump -> 0.036263003 SOL
```

| File | What it shows |
| --- | --- |
| `two-leg-arb.json` | Buys a token on PumpSwap and sells it on Orca. Gain: 0.000170968 SOL. |
| `three-leg-arb.json` | SOL to a token to USDC and back to SOL, over three pools. Gain: 0.000023962 SOL. |
| `trade-before.json` | An ordinary sale of 732,641 tokens on PumpSwap, which lowers the price there. Not an arbitrage. |
| `back-run.json` | The next transaction of the same block (slot 481377867). It buys on that PumpSwap pool and sells on Meteora: 0.020160948 SOL, of which 0.019237023 went to a landing service as a tip. |
| `sponsored-swap.json` | Crosses two pools, and the account that pays the network fee ends with 0.004575 USDC more. Still not an arbitrage: another signer sold its SOL and paid that amount for the service. |
| `wash-trade.json` | Buys and sells a token on one pool in one transaction. It makes volume and loses the pool fees. |

The same program reads a transaction or a whole block from an RPC:

```sh
cargo run --release -p solana-analytics-cli -- 3t1XwixqSpcU7UydMQhBfxfGB6R6WBEj9GjQ8TE8QZ9VfWn9mMtt27bDJKZvjeVm9ZtMLRPVnRDsLktRUchaWE2V
cargo run --release -p solana-analytics-cli -- 481384168
```

It asks the public mainnet RPC, which limits how often you can ask. Use another one with
`--rpc URL` or `SOLANA_RPC_URL`.

`crates/cli/tests/examples.rs` runs these files as tests. Its expected amounts were worked out from
the balance changes in each file.
