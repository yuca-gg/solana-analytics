-- The per-token tables of the Long Tail MEV Atlas, kept up to date by materialized views on the
-- source tables `swaps` and `arbs`:
--
--   clickhouse client -d atlas --multiquery < crates/api/clickhouse/rollups.sql
--
-- A view only sees rows inserted after it exists: run this before loading the two tables, or insert
-- each view's SELECT into its table once per epoch already loaded. `bucket` is 9,000 slots.
--
-- A swap counts when it landed and exactly one side is a base mint (SOL, USDC, USDT, USD1, USDS);
-- `token` is the other side. Volumes are raw: SOL in lamports, stablecoins in micro-units, priced
-- when read. The wash_* columns are the part of them made by same-pool round trips.

CREATE TABLE IF NOT EXISTS agg_token_hourly (
    epoch UInt32, bucket UInt64, token String,
    swaps AggregateFunction(count),
    traders AggregateFunction(uniq, String),
    pools AggregateFunction(uniq, String),
    sol_vol AggregateFunction(sum, UInt64),
    usd_vol AggregateFunction(sum, UInt64),
    wash_sol_vol AggregateFunction(sum, UInt64),
    wash_usd_vol AggregateFunction(sum, UInt64)
) ENGINE = AggregatingMergeTree PARTITION BY epoch ORDER BY (epoch, token, bucket);

CREATE MATERIALIZED VIEW IF NOT EXISTS agg_token_hourly_mv TO agg_token_hourly AS
    WITH 'So11111111111111111111111111111111111111112' AS SOL,
         'EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v' AS USDC,
         'Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB' AS USDT,
         'USD1ttGY1N17NEEHLmELoaybftRBUSErhqYiQzvEmuB' AS USD1,
         'USDSwr9ApdHk5bvJKMjzff41FfuX8bSxdKcR81vTwcA' AS USDS
    SELECT epoch, intDiv(slot, 9000) AS bucket,
           if(mint_in IN (SOL,USDC,USDT,USD1,USDS), mint_out, mint_in) AS token,
           countState() AS swaps,
           uniqState(fee_payer) AS traders,
           uniqState(pool) AS pools,
           sumState(multiIf(mint_in = SOL, amount_in, mint_out = SOL, amount_out, 0)) AS sol_vol,
           sumState(multiIf(mint_in IN (USDC,USDT,USD1,USDS), amount_in,
                            mint_out IN (USDC,USDT,USD1,USDS), amount_out, 0)) AS usd_vol,
           sumState(if(is_wash = 1,
                       multiIf(mint_in = SOL, amount_in, mint_out = SOL, amount_out, 0), 0)) AS wash_sol_vol,
           sumState(if(is_wash = 1,
                       multiIf(mint_in IN (USDC,USDT,USD1,USDS), amount_in,
                               mint_out IN (USDC,USDT,USD1,USDS), amount_out, 0), 0)) AS wash_usd_vol
    FROM swaps
    WHERE (mint_in IN (SOL,USDC,USDT,USD1,USDS)) != (mint_out IN (SOL,USDC,USDT,USD1,USDS))
      AND success = 1
      AND if(mint_in IN (SOL,USDC,USDT,USD1,USDS), amount_in, amount_out) > 0
    GROUP BY epoch, bucket, token;

-- The same swaps per pool.
CREATE TABLE IF NOT EXISTS agg_token_pool_hourly (
    epoch UInt32, bucket UInt64, token String, pool String, dex LowCardinality(String),
    swaps AggregateFunction(count),
    sol_vol AggregateFunction(sum, UInt64),
    usd_vol AggregateFunction(sum, UInt64)
) ENGINE = AggregatingMergeTree PARTITION BY epoch ORDER BY (epoch, token, bucket, pool, dex);

CREATE MATERIALIZED VIEW IF NOT EXISTS agg_token_pool_hourly_mv TO agg_token_pool_hourly AS
    WITH 'So11111111111111111111111111111111111111112' AS SOL,
         'EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v' AS USDC,
         'Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB' AS USDT,
         'USD1ttGY1N17NEEHLmELoaybftRBUSErhqYiQzvEmuB' AS USD1,
         'USDSwr9ApdHk5bvJKMjzff41FfuX8bSxdKcR81vTwcA' AS USDS
    SELECT epoch, intDiv(slot, 9000) AS bucket,
           if(mint_in IN (SOL,USDC,USDT,USD1,USDS), mint_out, mint_in) AS token,
           pool, dex_label AS dex,
           countState() AS swaps,
           sumState(multiIf(mint_in = SOL, amount_in, mint_out = SOL, amount_out, 0)) AS sol_vol,
           sumState(multiIf(mint_in IN (USDC,USDT,USD1,USDS), amount_in,
                            mint_out IN (USDC,USDT,USD1,USDS), amount_out, 0)) AS usd_vol
    FROM swaps
    WHERE (mint_in IN (SOL,USDC,USDT,USD1,USDS)) != (mint_out IN (SOL,USDC,USDT,USD1,USDS))
      AND success = 1
      AND if(mint_in IN (SOL,USDC,USDT,USD1,USDS), amount_in, amount_out) > 0
    GROUP BY epoch, bucket, token, pool, dex;

-- Arbs per exploited token; `token` is empty when the detector named none. Profit is valued for the
-- base mints only: SOL at the price stored with the arb, stablecoins at one dollar. An arb that
-- profits in another mint is counted and not valued.
CREATE TABLE IF NOT EXISTS agg_token_arb_hourly (
    epoch UInt32, bucket UInt64, token String,
    arbs AggregateFunction(count),
    searchers AggregateFunction(uniq, String),
    profit_sol AggregateFunction(sum, Int64),
    profit_sol_usd AggregateFunction(sum, Float64),
    profit_stable AggregateFunction(sum, Int64),
    legs2 AggregateFunction(sum, UInt64),
    legs3 AggregateFunction(sum, UInt64),
    legs4p AggregateFunction(sum, UInt64)
) ENGINE = AggregatingMergeTree PARTITION BY epoch ORDER BY (epoch, token, bucket);

CREATE MATERIALIZED VIEW IF NOT EXISTS agg_token_arb_hourly_mv TO agg_token_arb_hourly AS
    WITH 'So11111111111111111111111111111111111111112' AS SOL,
         'EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v' AS USDC,
         'Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB' AS USDT,
         'USD1ttGY1N17NEEHLmELoaybftRBUSErhqYiQzvEmuB' AS USD1,
         'USDSwr9ApdHk5bvJKMjzff41FfuX8bSxdKcR81vTwcA' AS USDS
    SELECT epoch, intDiv(slot, 9000) AS bucket, token,
           countState() AS arbs,
           uniqState(fee_payer) AS searchers,
           sumState(if(profit_mint = SOL, profit, 0)) AS profit_sol,
           sumState(if(profit_mint = SOL, profit / 1e9 * sol_price_usd, 0.)) AS profit_sol_usd,
           sumState(if(profit_mint IN (USDC,USDT,USD1,USDS), profit, 0)) AS profit_stable,
           sumState(toUInt64(leg_count = 2)) AS legs2,
           sumState(toUInt64(leg_count = 3)) AS legs3,
           sumState(toUInt64(leg_count >= 4)) AS legs4p
    FROM arbs
    GROUP BY epoch, bucket, token;
