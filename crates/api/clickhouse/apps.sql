-- The per-app tables of the Long Tail MEV Atlas, built for one epoch at a time:
--
--   clickhouse client -d atlas --param_epoch=1108 --multiquery < crates/api/clickhouse/apps.sql
--
-- Input: `app_trades`, one row per transaction that paid a trading app's fee wallet (the app's name
-- and the transaction's signature), plus the source tables `swaps` and `arbs`. A transaction that
-- paid two apps belongs to neither. Running an epoch again replaces it.

CREATE TABLE IF NOT EXISTS app_trades (
    epoch UInt32, slot UInt64, signature String, app LowCardinality(String)
) ENGINE = ReplacingMergeTree PARTITION BY epoch ORDER BY (slot, signature, app);

-- What each app's users traded, per token and bucket of 9,000 slots. Same legs as the token volume:
-- landed, exactly one side a base mint, no same-pool round trips. SOL in lamports, stablecoins in
-- micro-units.
CREATE TABLE IF NOT EXISTS agg_app_token_hourly (
    epoch UInt32, bucket UInt64, app LowCardinality(String), token String,
    trades UInt64, sol_vol UInt64, usd_vol UInt64
) ENGINE = MergeTree PARTITION BY epoch ORDER BY (epoch, app, token, bucket);

-- The back-runs of those trades: the arb's signature and the app whose trade it followed.
CREATE TABLE IF NOT EXISTS app_backruns (
    epoch UInt32, slot UInt64, signature String, app LowCardinality(String)
) ENGINE = MergeTree PARTITION BY epoch ORDER BY (slot, signature);

DELETE FROM agg_app_token_hourly WHERE epoch = {epoch:UInt32};
DELETE FROM app_backruns WHERE epoch = {epoch:UInt32};

INSERT INTO agg_app_token_hourly
WITH 'So11111111111111111111111111111111111111112' AS SOL,
     ['EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v', 'Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB',
      'USD1ttGY1N17NEEHLmELoaybftRBUSErhqYiQzvEmuB', 'USDSwr9ApdHk5bvJKMjzff41FfuX8bSxdKcR81vTwcA'] AS STABLE
SELECT {epoch:UInt32}, intDiv(s.slot, 9000), t.app_name, s.token,
       uniqExact(s.signature), sum(s.sol), sum(s.usd)
FROM (
    SELECT slot, signature,
           if(mint_in = SOL OR has(STABLE, mint_in), mint_out, mint_in) AS token,
           multiIf(mint_in = SOL, amount_in, mint_out = SOL, amount_out, 0) AS sol,
           multiIf(has(STABLE, mint_in), amount_in, has(STABLE, mint_out), amount_out, 0) AS usd
    FROM swaps FINAL
    WHERE epoch = {epoch:UInt32} AND success = 1 AND is_wash = 0
      AND signature IN (SELECT signature FROM app_trades WHERE epoch = {epoch:UInt32})
      AND (mint_in = SOL OR has(STABLE, mint_in)) != (mint_out = SOL OR has(STABLE, mint_out))
      AND if(mint_in = SOL OR has(STABLE, mint_in), amount_in, amount_out) > 0
) AS s
INNER JOIN (
    SELECT signature, any(app) AS app_name FROM app_trades WHERE epoch = {epoch:UInt32}
    GROUP BY signature HAVING uniqExact(app) = 1
) AS t ON t.signature = s.signature
GROUP BY 2, 3, 4;

-- The trigger and its arb share a block, so they share the epoch.
INSERT INTO app_backruns
SELECT {epoch:UInt32}, a.slot, a.signature, t.app_name
FROM (
    SELECT slot, signature, trigger_sig FROM arbs FINAL
    WHERE epoch = {epoch:UInt32} AND trigger_sig != ''
) AS a
INNER JOIN (
    SELECT signature, any(app) AS app_name FROM app_trades WHERE epoch = {epoch:UInt32}
    GROUP BY signature HAVING uniqExact(app) = 1
) AS t ON t.signature = a.trigger_sig;
