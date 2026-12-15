//! The window's arbs with and without a recorded Jito tip, and what they paid (`/arbs/landing`).

use std::collections::HashMap;

use clickhouse::{Row, error::Error};
use serde::{Deserialize, Serialize};

use crate::{
    analytics::{ArbScope, CellRow, DISTANCE_EDGES, LONG_TAIL_ARBS, SIZE_EDGES, tally},
    chain::{BUCKET_SLOTS, Chain, Resolved},
    params::SOL_MINT,
    state::round2,
    store::{BACKGROUND_QUERY_SECS, Store, timed},
    time::iso8601,
};

/// Lower edges in percent of the cost-share bands after the first, which starts at 0.
const COST_EDGES: [f64; 6] = [1.0, 5.0, 10.0, 25.0, 50.0, 100.0];

/// Arbs whose recorded cost takes a share of their profit within one band.
#[derive(Debug, Row, Deserialize)]
pub(crate) struct CostBandRow {
    band: u32,
    arbs: u64,
    usd: f64,
    cost_usd: f64,
    /// The arbs that cost more than they made, and by how much.
    losing: u64,
    loss_usd: f64,
}

impl Store {
    pub(crate) async fn cost_bands(&self, scope: ArbScope<'_>) -> Result<Vec<CostBandRow>, Error> {
        // SOL profits compare in lamports: an arb recorded without a price still has its share.
        let sql = format!(
            "SELECT toUInt32(arrayCount(e -> percent >= e, ?)) AS band, count() AS arbs,
                    sum(usd) AS total, sum(cost), countIf(percent > 100) AS losing,
                    sumIf(cost - usd, percent > 100)
             FROM (SELECT usd, base_fee + priority_fee + jito_tip AS lamports,
                          lamports / 1e9 * sol_price_usd AS cost,
                          100 * if(profit_mint = ?, lamports / profit, cost / usd) AS percent
                   FROM {LONG_TAIL_ARBS})
             GROUP BY band"
        );
        let q = self
            .query(&sql, BACKGROUND_QUERY_SECS)
            .bind(&COST_EDGES[..])
            .bind(SOL_MINT);
        timed("cost_bands", scope.bind(q).fetch_all()).await
    }
}

/// The contract's `ArbSplit`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Split {
    arb_count: u64,
    arb_value_usd: f64,
}

impl From<(u64, f64)> for Split {
    fn from((arb_count, usd): (u64, f64)) -> Self {
        Self {
            arb_count,
            arb_value_usd: round2(usd),
        }
    }
}

/// The contract's `ArbLandingResponse`, less the window.
#[derive(Debug, Serialize)]
pub(crate) struct Landing {
    bucket_slots: u64,
    tipped: Tipped,
    untipped: Untipped,
    at_a_loss: AtALoss,
    series: Vec<Point>,
    by_size: Vec<SizeBand>,
    by_distance: Vec<DistanceBand>,
    by_cost_share: Vec<CostBand>,
}

#[derive(Debug, Serialize)]
struct Tipped {
    #[serde(flatten)]
    split: Split,
    jito_tips_usd: f64,
    priority_fees_usd: f64,
    base_fees_usd: f64,
}

#[derive(Debug, Serialize)]
struct Untipped {
    #[serde(flatten)]
    split: Split,
    priority_fees_usd: f64,
    base_fees_usd: f64,
}

#[derive(Debug, Serialize)]
struct AtALoss {
    arb_count: u64,
    loss_usd: f64,
}

#[derive(Debug, Serialize)]
struct Point {
    start_time: String,
    tipped: Split,
    untipped: Split,
    jito_tips_usd: f64,
    priority_fees_usd: f64,
}

#[derive(Debug, Serialize)]
struct SizeBand {
    min_usd: f64,
    max_usd: Option<f64>,
    tipped: Split,
    untipped: Split,
    cost_usd: f64,
}

#[derive(Debug, Serialize)]
struct DistanceBand {
    min: u32,
    max: Option<u32>,
    tipped: Split,
    untipped: Split,
}

#[derive(Debug, Serialize)]
struct CostBand {
    from_percent: f64,
    to_percent: Option<f64>,
    arb_count: u64,
    arb_value_usd: f64,
    cost_usd: f64,
}

/// The arbs of the cells that pass `keep`, with a Jito tip and without.
fn split(cells: &[CellRow], keep: impl Fn(&CellRow) -> bool) -> (Split, Split) {
    let side = |tipped| tally(cells, |c| (c.tipped > 0) == tipped && keep(c)).into();
    (side(true), side(false))
}

pub(crate) fn landing(
    chain: &Chain,
    r: &Resolved,
    cells: &[CellRow],
    cost_bands: &[CostBandRow],
) -> Landing {
    let fees = |tipped: bool, f: fn(&CellRow) -> f64| {
        let side = cells.iter().filter(|c| (c.tipped > 0) == tipped);
        round2(side.map(f).sum())
    };
    let (tipped, untipped) = split(cells, |_| true);

    #[derive(Clone, Copy, Default)]
    struct Sums {
        tipped: (u64, f64),
        untipped: (u64, f64),
        tips: f64,
        priority: f64,
    }
    let mut by_bucket: HashMap<u64, Sums> = HashMap::new();
    for c in cells {
        let b = by_bucket.entry(c.bucket).or_default();
        let side = if c.tipped > 0 {
            &mut b.tipped
        } else {
            &mut b.untipped
        };
        side.0 += c.arbs;
        side.1 += c.usd;
        b.tips += c.jito_tip_usd;
        b.priority += c.priority_fee_usd;
    }

    Landing {
        bucket_slots: BUCKET_SLOTS,
        tipped: Tipped {
            split: tipped,
            jito_tips_usd: fees(true, |c| c.jito_tip_usd),
            priority_fees_usd: fees(true, |c| c.priority_fee_usd),
            base_fees_usd: fees(true, |c| c.base_fee_usd),
        },
        untipped: Untipped {
            split: untipped,
            priority_fees_usd: fees(false, |c| c.priority_fee_usd),
            base_fees_usd: fees(false, |c| c.base_fee_usd),
        },
        at_a_loss: AtALoss {
            arb_count: cost_bands.iter().map(|b| b.losing).sum(),
            loss_usd: round2(cost_bands.iter().map(|b| b.loss_usd).sum()),
        },
        series: chain
            .buckets
            .range(r.first_bucket..=r.last_bucket)
            .map(|(id, b)| {
                let sums = by_bucket.get(id).copied().unwrap_or_default();
                Point {
                    start_time: iso8601(b.start_time),
                    tipped: sums.tipped.into(),
                    untipped: sums.untipped.into(),
                    jito_tips_usd: round2(sums.tips),
                    priority_fees_usd: round2(sums.priority),
                }
            })
            .collect(),
        by_size: (0..=SIZE_EDGES.len())
            .map(|i| {
                let in_band = |c: &CellRow| c.size_band as usize == i;
                let (tipped, untipped) = split(cells, in_band);
                let costs = cells
                    .iter()
                    .filter(|c| in_band(c))
                    .map(|c| c.base_fee_usd + c.priority_fee_usd + c.jito_tip_usd);
                SizeBand {
                    min_usd: if i == 0 { 0.0 } else { SIZE_EDGES[i - 1] },
                    max_usd: SIZE_EDGES.get(i).copied(),
                    tipped,
                    untipped,
                    cost_usd: round2(costs.sum()),
                }
            })
            .collect(),
        by_distance: (0..=DISTANCE_EDGES.len())
            .map(|i| {
                let (tipped, untipped) = split(cells, |c| c.distance as usize == i + 1);
                DistanceBand {
                    min: if i == 0 { 1 } else { DISTANCE_EDGES[i - 1] },
                    max: DISTANCE_EDGES.get(i).map(|e| e - 1),
                    tipped,
                    untipped,
                }
            })
            .collect(),
        by_cost_share: (0..=COST_EDGES.len())
            .map(|i| {
                let row = cost_bands.iter().find(|b| b.band as usize == i);
                CostBand {
                    from_percent: if i == 0 { 0.0 } else { COST_EDGES[i - 1] },
                    to_percent: COST_EDGES.get(i).copied(),
                    arb_count: row.map_or(0, |b| b.arbs),
                    arb_value_usd: round2(row.map_or(0.0, |b| b.usd)),
                    cost_usd: round2(row.map_or(0.0, |b| b.cost_usd)),
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analytics::tests::cell, chain::tests::chain, params::Window};

    #[test]
    fn every_split_adds_up_to_both_sides() {
        let chain = chain(5, 600);
        let r = chain.resolve(Window::H1).expect("window");
        let tipped = |c: CellRow| CellRow { tipped: 1, ..c };
        let untipped = |c: CellRow| CellRow {
            jito_tip_usd: 0.0,
            ..c
        };
        let cells = [
            untipped(cell(r.first_bucket, 0, 0, 100, 0.5)),
            tipped(cell(r.first_bucket, 3, 1, 4, 16.0)),
            untipped(cell(r.last_bucket, 3, 1, 2, 8.0)),
            tipped(cell(r.last_bucket, 6, 5, 1, 1_500.0)),
        ];
        let band = |band, arbs, usd, cost_usd, losing, loss_usd| CostBandRow {
            band,
            arbs,
            usd,
            cost_usd,
            losing,
            loss_usd,
        };
        let bands = [
            band(0, 7, 1_524.0, 5.0, 0, 0.0),
            band(6, 100, 0.5, 0.75, 90, 0.25),
        ];
        let l = landing(&chain, &r, &cells, &bands);
        let s = |arb_count, arb_value_usd| Split {
            arb_count,
            arb_value_usd,
        };
        assert_eq!(
            (l.tipped.split, l.untipped.split),
            (s(5, 1_516.0), s(102, 8.5))
        );
        assert_eq!(l.tipped.jito_tips_usd, 2.0);
        assert_eq!(
            (l.tipped.priority_fees_usd, l.untipped.priority_fees_usd),
            (1.0, 1.0)
        );
        assert_eq!((l.at_a_loss.arb_count, l.at_a_loss.loss_usd), (90, 0.25));

        assert_eq!(l.series.len(), chain.prices(&r).0.len());
        assert_eq!(
            (l.series[0].tipped, l.series[0].untipped),
            (s(4, 16.0), s(100, 0.5))
        );
        assert_eq!(l.series[1].tipped, s(0, 0.0));

        assert_eq!(
            (l.by_size[3].tipped, l.by_size[3].untipped),
            (s(4, 16.0), s(2, 8.0))
        );
        assert_eq!(l.by_size[3].cost_usd, 2.5);
        let near = &l.by_distance[0];
        assert_eq!(
            (near.min, near.max, near.untipped.arb_count),
            (1, Some(1), 2)
        );
        assert_eq!(l.by_distance[4].tipped, s(1, 1_500.0));

        let edges: Vec<_> = l
            .by_cost_share
            .iter()
            .map(|b| (b.from_percent, b.to_percent, b.arb_count))
            .collect();
        assert_eq!(edges.len(), 7);
        assert_eq!(
            (edges[0], edges[1], edges[6]),
            ((0.0, Some(1.0), 7), (1.0, Some(5.0), 0), (100.0, None, 100))
        );
    }
}
