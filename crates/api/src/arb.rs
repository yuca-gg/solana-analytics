//! One arb, swap by swap (`/arbs/{slot}/{signature}`).

use clickhouse::{Row, error::Error};
use serde::{Deserialize, Serialize};

use crate::{
    analytics::{ArbScope, Hop, TopArb},
    api::from_classify,
    chain::BUCKET_SLOTS,
    error::{ApiError, from_store},
    feed::{SLOTS_PER_EPOCH, Trigger},
    searchers::program_id,
    state::{AppState, round2},
    store::{REQUEST_QUERY_SECS, Span, Store, timed},
};

/// Seconds each side of an arb its leader's client is taken from.
const DAY: i64 = 86_400;
/// Slots each side of an arb whose arbs tell a pool's DEX.
const NEAR_SLOTS: u64 = 12 * BUCKET_SLOTS;

/// What the other views do not read of an arb.
#[derive(Debug, Row, Deserialize)]
struct ExtraRow {
    fee_payer: String,
    program: String,
    base_fee: u64,
    priority_fee: u64,
    jito_tip: u64,
    leg_amount_in: Vec<u64>,
    leg_amount_out: Vec<u64>,
}

impl Store {
    async fn arb_extra(&self, scope: ArbScope<'_>, signature: &str) -> Result<ExtraRow, Error> {
        let q = self.query(
            "SELECT fee_payer, program, base_fee, priority_fee, jito_tip, leg_amount_in,
                    leg_amount_out
             FROM arbs FINAL WHERE epoch = ? AND slot = ? AND signature = ?",
            REQUEST_QUERY_SECS,
        );
        timed(
            "arb_extra",
            q.bind(scope.span.first_epoch)
                .bind(scope.first_slot)
                .bind(signature)
                .fetch_one(),
        )
        .await
    }
}

/// The contract's `ArbDetail`.
#[derive(Debug, Serialize)]
pub(crate) struct ArbDetail {
    #[serde(flatten)]
    arb: TopArb,
    searcher: String,
    program: Option<String>,
    leader: String,
    sol_price_usd: f64,
    base_fee_lamports: String,
    priority_fee_lamports: String,
    jito_tip_lamports: String,
    base_fee_usd: f64,
    priority_fee_usd: f64,
    jito_tip_usd: f64,
    swaps: Vec<Swap>,
    trigger: Option<Trigger>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Swap {
    dex: String,
    pool: Option<String>,
    mint_in: String,
    mint_out: String,
    amount_in: String,
    amount_out: String,
}

/// The legs of `route` with their mints and amounts in and out. A leg whose amounts were not
/// recorded has empty mints. The arb then has no swaps: part of a path would read as all of it.
fn swaps(route: &[Hop], mints: [Vec<String>; 2], amounts: [&[u64]; 2]) -> Vec<Swap> {
    let recorded = mints
        .iter()
        .all(|m| m.len() == route.len() && m.iter().all(|mint| !mint.is_empty()))
        && amounts.iter().all(|a| a.len() == route.len());
    if !recorded {
        return Vec::new();
    }
    let [mints_in, mints_out] = mints;
    let legs = route.iter().zip(mints_in.into_iter().zip(mints_out));
    legs.zip(amounts[0].iter().zip(amounts[1]))
        .map(
            |((hop, (mint_in, mint_out)), (amount_in, amount_out))| Swap {
                dex: hop.dex.clone(),
                pool: hop.pool.clone(),
                mint_in,
                mint_out,
                amount_in: amount_in.to_string(),
                amount_out: amount_out.to_string(),
            },
        )
        .collect()
}

/// The arb `signature` of `slot`, labelled as `/arbs` labels it. `unknown_arb` when there is none
/// or its token is not long tail.
pub(crate) async fn detail(
    st: &AppState,
    slot: u64,
    signature: &str,
) -> Result<ArbDetail, ApiError> {
    let failed = |e: Error| from_store("arb", &e);
    let epoch = slot / SLOTS_PER_EPOCH;
    let span = Span {
        first_epoch: epoch as u32,
        last_epoch: epoch as u32,
        first_bucket: epoch * SLOTS_PER_EPOCH / BUCKET_SLOTS,
        last_bucket: ((epoch + 1) * SLOTS_PER_EPOCH - 1) / BUCKET_SLOTS,
    };
    let scope = ArbScope {
        span,
        first_slot: slot,
        last_slot: slot,
        excluded: &[],
    };
    let row = st.store.arbs_from(scope, 0.0).await.map_err(failed)?;
    let row = row.into_iter().find(|a| a.signature == signature);
    let a = row.ok_or(ApiError::UnknownArb)?;
    let class = st.classifier.classify(&a.token).await;
    if !class.map_err(|e| from_classify(&e))?.long_tail {
        return Err(ApiError::UnknownArb);
    }

    let slots = [slot];
    let time = st.store.block_times(&slots).await.map_err(failed)?;
    let time = *time.get(&slot).ok_or(ApiError::Unavailable)?;
    let trigger = [a.trigger_sig.as_str()];
    let trigger = if a.trigger_sig.is_empty() {
        &[]
    } else {
        &trigger[..]
    };
    // What a pool trades shows over days. A pool only arbs traded gets its DEX from the arbs of
    // the hours around: those of a whole epoch take seconds to read.
    let near = ArbScope {
        span: Span {
            first_epoch: span.first_epoch.saturating_sub(1),
            last_epoch: span.last_epoch + 1,
            first_bucket: 0,
            last_bucket: u64::MAX,
        },
        first_slot: slot.saturating_sub(NEAR_SLOTS),
        last_slot: slot + NEAR_SLOTS,
        ..scope
    };
    let read = async {
        let extra = st.store.arb_extra(scope, signature).await?;
        let trades = st.store.legs_of(span, &slots, trigger).await?;
        let apps = st.store.apps_of(span, &slots, &[signature]).await?;
        let labels = st.store.pool_labels(near, &a.pools).await?;
        let (epoch, from, to) = (span.first_epoch, time - DAY, time + DAY);
        let clients = st.store.leader_clients(epoch, epoch, from, to).await?;
        Ok((extra, trades, apps, labels, clients))
    };
    let (x, trades, apps, labels, clients) = read.await.map_err(failed)?;
    let clients = clients
        .into_iter()
        .map(|c| (c.identity, c.client))
        .collect();

    let trade = trades.get(&a.trigger_sig).map_or(&[][..], Vec::as_slice);
    let usd = |lamports: u64| round2(lamports as f64 / 1e9 * a.sol_price_usd);
    let (base_fee_usd, priority_fee_usd, jito_tip_usd) =
        (usd(x.base_fee), usd(x.priority_fee), usd(x.jito_tip));
    let trigger = (!a.trigger_sig.is_empty()).then(|| Trigger::new(&a, trade));
    let (leader, sol_price_usd) = (a.leader.clone(), round2(a.sol_price_usd));
    let mints = [a.leg_mint_in.clone(), a.leg_mint_out.clone()];
    let arb = TopArb::new(a, time, trade, &apps, &labels, &clients);
    Ok(ArbDetail {
        swaps: swaps(&arb.route, mints, [&x.leg_amount_in, &x.leg_amount_out]),
        arb,
        searcher: x.fee_payer,
        program: program_id(x.program),
        leader,
        sol_price_usd,
        base_fee_lamports: x.base_fee.to_string(),
        priority_fee_lamports: x.priority_fee.to_string(),
        jito_tip_lamports: x.jito_tip.to_string(),
        base_fee_usd,
        priority_fee_usd,
        jito_tip_usd,
        trigger,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_are_all_there_or_none_is() {
        let hop = |dex: &str, pool: Option<&str>| Hop {
            dex: dex.into(),
            pool: pool.map(str::to_owned),
        };
        let route = [hop("pumpswap", Some("P1")), hop("flint", None)];
        let own = |v: [&str; 2]| v.map(str::to_owned).to_vec();
        let got = swaps(
            &route,
            [own(["SOL", "T"]), own(["T", "SOL"])],
            [&[5, u64::MAX], &[u64::MAX, 6]],
        );
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[1],
            Swap {
                dex: "flint".into(),
                pool: None,
                mint_in: "T".into(),
                mint_out: "SOL".into(),
                amount_in: "18446744073709551615".into(),
                amount_out: "6".into(),
            }
        );
        let one_unknown = swaps(
            &route,
            [own(["SOL", ""]), own(["T", ""])],
            [&[5, 0], &[7, 0]],
        );
        assert!(one_unknown.is_empty());
        let short = swaps(
            &route,
            [own(["SOL", "T"]), own(["T", "SOL"])],
            [&[5], &[7, 6]],
        );
        assert!(short.is_empty());
    }
}
