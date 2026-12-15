-- The ClickHouse user the Atlas API connects as: read-only, on the tables it reads, with per-query
-- limits and a per-minute quota as a backstop behind the API's own rate limits and caches.
--
-- Apply as an admin, after replacing the password hash placeholder:
--   printf '%s' "$PASSWORD" | sha256sum      # the hex digest goes in place of the placeholder
--   clickhouse-client --multiquery < readonly_user.sql
-- and give the API the same user and password (ATLAS_API_CH_USER, ATLAS_API_CH_PASSWORD).
-- The statements are idempotent; to change a limit, edit it here and use ALTER, or DROP and re-run.

-- Read-only by grants: the user holds SELECT on nine tables and nothing else (no INSERT, DDL or
-- temporary tables). The profile does not set `readonly`: the Rust client sends `readonly=1` with
-- every long (POST) query, which ClickHouse refuses under `readonly = 1` or `2` ("Cannot modify
-- 'readonly' setting in readonly mode"). The API sets its own per-query max_execution_time,
-- within the constraints below.
CREATE SETTINGS PROFILE IF NOT EXISTS atlas_api_profile SETTINGS
    max_execution_time = 10 MAX 60,
    max_memory_usage = 2000000000 MAX 4000000000,
    max_concurrent_queries_for_user = 16;

-- Per minute: what the API's refresh job and a busy minute of per-token requests need, with
-- headroom. Exceeding it makes the API answer 503 `unavailable` until the minute rolls over.
CREATE QUOTA IF NOT EXISTS atlas_api_quota
    FOR INTERVAL 1 minute MAX queries = 3000, execution_time = 600, read_rows = 20000000000;

CREATE USER IF NOT EXISTS atlas_api
    IDENTIFIED WITH sha256_hash BY 'REPLACE_WITH_SHA256_HEX_OF_THE_PASSWORD'
    SETTINGS PROFILE 'atlas_api_profile';

ALTER QUOTA atlas_api_quota TO atlas_api;

GRANT SELECT ON atlas.blocks TO atlas_api;
GRANT SELECT ON atlas.arbs TO atlas_api;
GRANT SELECT ON atlas.swaps TO atlas_api;
GRANT SELECT ON atlas.validator_snapshots TO atlas_api;
GRANT SELECT ON atlas.agg_token_hourly TO atlas_api;
GRANT SELECT ON atlas.agg_token_pool_hourly TO atlas_api;
GRANT SELECT ON atlas.agg_token_arb_hourly TO atlas_api;
GRANT SELECT ON atlas.agg_app_token_hourly TO atlas_api;
GRANT SELECT ON atlas.app_backruns TO atlas_api;
