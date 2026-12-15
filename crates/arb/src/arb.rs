//! State-free arbitrage and swap detection from the transaction's token-balance deltas and its
//! decoded swap legs ([`crate::decode::decode_swap_legs`]). It is deliberately conservative: a
//! transaction that does not meet a strict signature is not reported.
//!
//! - An ARBITRAGE is the fee payer netting exactly one base mint positive and zero on every other mint,
//!   a cycle closed across at least [`MIN_ARB_LEGS`] decoded venue swap legs, with the profit
//!   CORROBORATED by the legs' flow on its mint (a leg spends it, or the delta is a sliver of what the
//!   legs produced - see [`detect_arb`]). Only the fee payer is read
//!   as the arbitrageur: scanning every owner would flag a pool vault that merely accumulates a base
//!   mint during a multi-hop swap (a Jupiter route can leave a wSOL vault net-positive, liquidity flow
//!   rather than arbitrage). The decoded-legs requirement is what separates a real two-pool cycle from a
//!   market-maker fill, which has the same balance-delta shape; the flow corroboration is what separates
//!   both from an external deposit funneled through one-way swap legs (a vault withdrawal, a
//!   leveraged-position close, a leftover sale), which nets the fee payer a base mint the legs never
//!   spent.
//! - A SIMPLE SWAP is the dominant swapper (the owner moving the most base-mint value) with exactly one
//!   mint down and one up. The swapper is not assumed to be the fee payer: a routed swap credits a user
//!   wallet or a PDA that often differs from it.
//!
//! Amounts are integer atomic units throughout, but nothing here is a value a trade settles on, only a
//! classification, so the `i128` deltas never feed a quote.

use std::collections::{BTreeMap, BTreeSet};

use crate::constants::mint::is_base_mint;
use solana_pubkey::Pubkey;

use crate::swap_leg::SwapLeg;
use crate::tx::TxMeta;

/// Minimum decoded swap legs an atomic arbitrage closes a cycle across: a single-leg trade is a swap or
/// a market-maker fill, not arbitrage. The detector gates on the count of decoded venue swap legs (see
/// `effective_legs`), not the token-flow heuristic.
pub const MIN_ARB_LEGS: usize = 2;

/// A genuine, non-base token mint: excludes the base denominations and the all-zero placeholder a
/// missing mint decodes to. The intermediate an arbitrage cycle routes through is one of these.
fn is_real_token(mint: &Pubkey) -> bool {
    *mint != Pubkey::default() && !is_base_mint(mint)
}

/// Net token delta per `(owner, mint)` across the transaction (`sum(post) - sum(pre)`), summed over the
/// owner's token accounts. Ordered, for a deterministic downstream scan.
pub fn owner_mint_deltas(tx: &impl TxMeta) -> BTreeMap<(Pubkey, Pubkey), i128> {
    let mut deltas: BTreeMap<(Pubkey, Pubkey), i128> = BTreeMap::new();
    for b in tx.token_balances() {
        *deltas.entry((b.owner, b.mint)).or_default() += b.delta();
    }
    deltas
}

/// A detected atomic arbitrage: the fee payer's net gain in a base mint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArbResult {
    /// The base mint the profit is denominated in.
    pub profit_mint: Pubkey,
    /// The profit, in that mint's atomic units (always positive).
    pub profit: i128,
}

/// When NO decoded leg spends the candidate profit mint (its purchase leg failed to decode, so the
/// round trip is unwitnessed), the delta is accepted only if the fee payer keeps at most
/// 1/this of what the decoded legs PRODUCED in that mint. A genuine arb whose spending leg is
/// undecoded still cycled the principal back, so its net is a sliver of the production; an external
/// deposit funneled through one-way legs (a vault withdrawal, a leveraged-position close, a
/// launchpad-leftover sale, a cross-wallet conversion) keeps most or ALL of it. On real mainnet
/// transactions, arbs with an undecoded spend leg keep at most about 6% of the production, while
/// external-principal shapes keep 16.5% or more (most about 100%, some MORE than the legs produced,
/// which is impossible for a self-financed cycle). 10 (keep at most 10%) sits between with margin
/// both ways.
pub const UNCORROBORATED_KEEP_DENOM: u128 = 10;

/// Detect the atomic-arb signature for `fee_payer`: their net delta is exactly one base mint positive
/// and zero on every other mint, across at least [`MIN_ARB_LEGS`] pools (`effective_legs`), with the
/// profit CORROBORATED by the decoded `legs` (the module's "cycle closed across decoded venue swap
/// legs" contract, enforced on the profit mint):
///
/// - a leg SPENDS the profit mint (`mint_in` = profit mint, the cycle's purchase side): the round
///   trip is witnessed and the delta is the profit;
/// - no leg spends it but legs PRODUCE it: accepted only under the
///   [`UNCORROBORATED_KEEP_DENOM`] sliver rule - a one-way funnel into the profit mint whose delta
///   keeps most of the production is an external deposit, not arbitrage;
/// - no decoded leg touches the profit mint at all: refused - a positive delta with zero leg
///   witness on its mint has no trade evidence behind it.
///
/// `None` if the cycle is open, leaves any other nonzero net (a left-over intermediate or a
/// negative base), spans too few pools, or fails the corroboration above. Only the fee payer is
/// read as the arbitrageur (see the module docs).
pub fn detect_arb(
    deltas: &BTreeMap<(Pubkey, Pubkey), i128>,
    legs: &[SwapLeg],
    effective_legs: usize,
    fee_payer: &Pubkey,
) -> Option<ArbResult> {
    if effective_legs < MIN_ARB_LEGS {
        return None;
    }
    let mut positive_base: Option<(Pubkey, i128)> = None;
    for (&(owner, mint), &delta) in deltas {
        if owner != *fee_payer || delta == 0 {
            continue;
        }
        if is_base_mint(&mint) && delta > 0 {
            if positive_base.is_some() {
                return None; // two positive base mints is not a clean single-base cycle
            }
            positive_base = Some((mint, delta));
        } else {
            return None; // an intermediate left over, or a negative base
        }
    }
    let (profit_mint, profit) = positive_base.filter(|(_, profit)| *profit > 0)?;
    // With no leg on the profit mint at all, nothing was produced and any profit is too much.
    if keeps_one_way_output(legs, &profit_mint, profit.unsigned_abs()) {
        return None;
    }
    Some(ArbResult {
        profit_mint,
        profit,
    })
}

/// A detected simple swap: `amount_in` of `mint_in` traded for `amount_out` of `mint_out`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimpleSwap {
    pub mint_in: Pubkey,
    pub mint_out: Pubkey,
    pub amount_in: u64,
    pub amount_out: u64,
}

/// Detect a simple swap from the dominant swapper's net deltas: the owner with exactly one mint down
/// and one up. The swapper is not assumed to be the fee payer. When several owners have a clean
/// one-in/one-out shape, the one moving the most base-mint value wins, then a signer over a non-signer,
/// then the larger raw input. `None` if no owner has a clean one-in/one-out shape.
pub fn detect_simple_swap(
    deltas: &BTreeMap<(Pubkey, Pubkey), i128>,
    signers: &BTreeSet<Pubkey>,
) -> Option<SimpleSwap> {
    let mut by_owner: BTreeMap<Pubkey, Vec<(Pubkey, i128)>> = BTreeMap::new();
    for (&(owner, mint), &delta) in deltas {
        if delta != 0 {
            by_owner.entry(owner).or_default().push((mint, delta));
        }
    }

    let mut best: Option<SimpleSwap> = None;
    // Rank: (base-mint leg value, is signer, raw input), then the (mint_in, mint_out) base58 strings as
    // a final deterministic tie-break (two owners can tie on the numeric rank). `is_signer` sits above
    // raw input so a single-MM prop-AMM fill, where the user and the mirror MM tie on base value, picks
    // the signing user rather than the MM's larger token leg (the pool/MM is a PDA, never a signer).
    let mut best_rank: (u64, bool, u64) = (0, false, 0);
    let mut best_keys: (String, String) = (String::new(), String::new());
    for (owner, mints) in &by_owner {
        let mut down: Option<(Pubkey, i128)> = None;
        let mut up: Option<(Pubkey, i128)> = None;
        let mut clean = true;
        for &(mint, delta) in mints {
            let slot = if delta < 0 { &mut down } else { &mut up };
            if slot.is_some() {
                clean = false;
                break;
            }
            *slot = Some((mint, delta));
        }
        if !clean {
            continue;
        }
        let (Some((mint_in, di)), Some((mint_out, dou))) = (down, up) else {
            continue;
        };
        let amount_in = u64::try_from(-di).unwrap_or(u64::MAX);
        let amount_out = u64::try_from(dou).unwrap_or(u64::MAX);
        let base_value = if is_base_mint(&mint_in) {
            amount_in
        } else if is_base_mint(&mint_out) {
            amount_out
        } else {
            0
        };
        let (in_str, out_str) = (mint_in.to_string(), mint_out.to_string());
        let is_signer = signers.contains(owner);
        let take = best.is_none()
            || (
                base_value,
                is_signer,
                amount_in,
                in_str.as_str(),
                out_str.as_str(),
            ) > (
                best_rank.0,
                best_rank.1,
                best_rank.2,
                best_keys.0.as_str(),
                best_keys.1.as_str(),
            );
        if take {
            best = Some(SimpleSwap {
                mint_in,
                mint_out,
                amount_in,
                amount_out,
            });
            best_rank = (base_value, is_signer, amount_in);
            best_keys = (in_str, out_str);
        }
    }
    best
}

/// Whether a co-signer, and not the fee payer, made the trade. An arbitrageur signs alone, against
/// pools, which never sign. A co-signer that ends with more or less of a token is the trader; so is
/// one that ends with more or less of a base mint the route only spent or only produced. What the
/// fee payer gained is then a fee for relaying the trade.
///
/// `deltas` are without dust ([`without_dust`]).
pub fn cosigner_is_trader(
    deltas: &BTreeMap<(Pubkey, Pubkey), i128>,
    legs: &[SwapLeg],
    signers: &BTreeSet<Pubkey>,
    fee_payer: &Pubkey,
) -> bool {
    deltas.iter().any(|(&(owner, mint), &delta)| {
        let (spent, produced) = leg_flow(legs, &mint);
        delta != 0
            && owner != *fee_payer
            && signers.contains(&owner)
            && (is_real_token(&mint) || (spent == 0) != (produced == 0))
    })
}

/// What the legs took in and paid out of `mint`. Sums saturate; u64 amounts never reach that.
pub(crate) fn leg_flow(legs: &[SwapLeg], mint: &Pubkey) -> (u128, u128) {
    let sum = |side: fn(&SwapLeg) -> (Option<Pubkey>, u64)| {
        legs.iter()
            .map(side)
            .filter(|(m, _)| m.as_ref() == Some(mint))
            .fold(0u128, |sum, (_, amount)| {
                sum.saturating_add(u128::from(amount))
            })
    };
    (
        sum(|l| (l.mint_in, l.amount_in)),
        sum(|l| (l.mint_out, l.amount_out)),
    )
}

/// What the route gained in `mint` by its own legs, or `None` if a leg did not decode or the legs
/// show no gain (a hop is missing from them).
pub(crate) fn route_gain(legs: &[SwapLeg], mint: &Pubkey) -> Option<i128> {
    let decoded = legs
        .iter()
        .all(|l| l.mint_in.is_some() && l.mint_out.is_some());
    let (spent, produced) = leg_flow(legs, mint);
    let gain = i128::try_from(produced.checked_sub(spent)?).ok()?;
    (decoded && spent > 0 && gain > 0).then_some(gain)
}

/// A leftover of at most 1/this of what the legs moved in a token is rounding, not a position.
pub const DUST_DENOM: u128 = 1_000;

/// The deltas without the dust a round trip leaves in its intermediate tokens. Each pool rounds,
/// and some routes fix the next leg's input beforehand, so a cycle often ends holding a few units
/// of a token it bought and sold. Only a token the legs both produced and spent can leave dust: a
/// small amount of a token that went one way is a position. Base mints are never dust, the profit
/// is one of them.
pub fn without_dust(
    deltas: &BTreeMap<(Pubkey, Pubkey), i128>,
    legs: &[SwapLeg],
) -> BTreeMap<(Pubkey, Pubkey), i128> {
    let is_dust = |mint: &Pubkey, delta: i128| {
        let (spent, produced) = leg_flow(legs, mint);
        is_real_token(mint)
            && spent > 0
            && produced > 0
            && delta.unsigned_abs().saturating_mul(DUST_DENOM) <= spent.max(produced)
    };
    deltas
        .iter()
        .filter(|((_, mint), delta)| !is_dust(mint, **delta))
        .map(|(key, delta)| (*key, *delta))
        .collect()
}

/// Whether the legs produced `mint` without spending it, and `gain` is more than a
/// 1/[`UNCORROBORATED_KEEP_DENOM`] sliver of what they produced.
pub(crate) fn keeps_one_way_output(legs: &[SwapLeg], mint: &Pubkey, gain: u128) -> bool {
    let (spent, produced) = leg_flow(legs, mint);
    spent == 0 && gain.saturating_mul(UNCORROBORATED_KEEP_DENOM) > produced
}

/// The token an arbitrage cycle exploited: the non-base, non-placeholder mint with the largest gross
/// flow (the sum of `|delta|` across all owners). The arbitrageur's own net on it is ~0 (it buys then
/// sells the token), so the token never shows in the fee payer's deltas; it flows through the pool
/// vaults. `None` when no such mint moved (a same-pool cycle whose single vault nets to zero). Ties
/// break on the greater base58 mint, so the pick is deterministic.
pub fn exploited_token(deltas: &BTreeMap<(Pubkey, Pubkey), i128>) -> Option<Pubkey> {
    let mut flow: BTreeMap<Pubkey, u128> = BTreeMap::new();
    for (&(_owner, mint), &delta) in deltas {
        if delta == 0 || !is_real_token(&mint) {
            continue;
        }
        *flow.entry(mint).or_default() += delta.unsigned_abs();
    }
    flow.into_iter()
        .max_by_key(|(mint, gross)| (*gross, mint.to_string()))
        .map(|(mint, _)| mint)
}

/// The number of distinct pools a cross-pool cycle crossed, evidenced by the intermediate token's flow
/// without needing each leg's program decoded: the intermediate is bought at one pool and sold at
/// another, so each pool's vault nets nonzero under a distinct owner. A same-pool round trip cancels at
/// its one vault (0), so it is not read as a multi-leg cycle. Base mints (a pool legitimately
/// accumulates base liquidity) and all signers (a signer holding the token is a trader, not a pool) are
/// excluded.
pub fn cross_pool_legs(
    deltas: &BTreeMap<(Pubkey, Pubkey), i128>,
    signers: &BTreeSet<Pubkey>,
) -> usize {
    let mut owners: BTreeSet<Pubkey> = BTreeSet::new();
    for (&(owner, mint), &delta) in deltas {
        if signers.contains(&owner) || delta == 0 || !is_real_token(&mint) {
            continue;
        }
        owners.insert(owner);
    }
    owners.len()
}

/// Whether the decoded legs SPEND `profit_mint` and never give any of it back, with every leg
/// decoded. A cycle returns its principal plus the profit in the mint it started from, so some leg
/// (or a hidden hop, which shows as a venue-only leg) produces the profit mint. When all legs
/// decoded and none produced it, the fee payer's gain did not come out of the route: it is a
/// relayer's commission on the user's buy, a pump.fun buy relayed for a user, or an escrow release
/// whose remainder bought a token for the order's owner. [`detect_arb`]'s corroboration accepts these
/// because a leg does spend the profit mint, and [`cross_pool_legs`] reads the user holding what it
/// bought as a second pool: the buyer nets `-base / +token` exactly like the hidden pool of a real
/// cycle, and here it is a smart-wallet PDA, so no on-curve test separates them.
pub fn profit_mint_spent_never_returned(legs: &[SwapLeg], profit_mint: &Pubkey) -> bool {
    let all_decoded = legs
        .iter()
        .all(|l| l.mint_in.is_some() && l.mint_out.is_some());
    all_decoded
        && legs.iter().any(|l| l.mint_in == Some(*profit_mint))
        && !legs.iter().any(|l| l.mint_out == Some(*profit_mint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::mint;
    use crate::tx::{OwnedTx, TokenBalance};
    use std::str::FromStr;

    /// Map a test label to a deterministic key: a real base58 id (the wSOL/USDC mints) parses to its
    /// true key so the base-mint predicates fire; a synthetic label ("bot", "TOKENx") is hashed into a
    /// stable non-zero, non-base-mint key so it reads as a real token or owner.
    fn key(label: &str) -> Pubkey {
        if let Ok(p) = Pubkey::from_str(label) {
            return p;
        }
        let mut bytes = [0u8; 32];
        let lb = label.as_bytes();
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = lb[i % lb.len()].wrapping_add(i as u8).wrapping_add(1);
        }
        Pubkey::new_from_array(bytes)
    }

    /// Build a net-delta map directly from `(owner, mint, net_delta)` triples.
    fn deltas(entries: &[(&str, Pubkey, i128)]) -> BTreeMap<(Pubkey, Pubkey), i128> {
        let mut d = BTreeMap::new();
        for (owner, mint, delta) in entries {
            *d.entry((key(owner), *mint)).or_default() += *delta;
        }
        d
    }

    fn signers(labels: &[&str]) -> BTreeSet<Pubkey> {
        labels.iter().map(|l| key(l)).collect()
    }

    /// A decoded swap leg with just the flow fields the corroboration reads; everything else is a
    /// stable synthetic filler.
    fn leg(mint_in: Pubkey, amount_in: u64, mint_out: Pubkey, amount_out: u64) -> SwapLeg {
        SwapLeg {
            program: key("venue-program"),
            label: "test-venue",
            pool: vec![key("pool-vault")],
            pool_state: None,
            token: None,
            base: None,
            mint_in: Some(mint_in),
            mint_out: Some(mint_out),
            amount_in,
            amount_out,
            aggregator: None,
            dex_fee: 0,
            dex_fee_mint: None,
        }
    }

    /// A two-leg decoded round trip on `base`: spend `spent`, receive `back` through TOKENx.
    fn cycle_legs(base: Pubkey, spent: u64, back: u64) -> Vec<SwapLeg> {
        vec![
            leg(base, spent, key("TOKENx"), 1_000),
            leg(key("TOKENx"), 1_000, base, back),
        ]
    }

    // ---- detect_arb ----

    #[test]
    fn detects_clean_wsol_arb_cycle() {
        // bot nets +10 wSOL, intermediate token X nets 0; the legs witness the wSOL round trip.
        let d = deltas(&[("bot", mint::WSOL, 10), ("bot", key("TOKENx"), 0)]);
        let legs = cycle_legs(mint::WSOL, 1_000, 1_010);
        let r = detect_arb(&d, &legs, 2, &key("bot")).expect("arb");
        assert_eq!(r.profit_mint, mint::WSOL);
        assert_eq!(r.profit, 10);
    }

    #[test]
    fn arb_requires_two_legs() {
        let d = deltas(&[("bot", mint::WSOL, 10)]);
        let legs = cycle_legs(mint::WSOL, 1_000, 1_010);
        assert!(
            detect_arb(&d, &legs, 1, &key("bot")).is_none(),
            "one leg is a round trip, not an arb"
        );
        assert!(
            detect_arb(&d, &legs, 2, &key("bot")).is_some(),
            "two legs qualifies"
        );
    }

    #[test]
    fn arb_rejects_nonzero_intermediate() {
        // ends holding extra TOKENx: not a clean cycle.
        let d = deltas(&[("bot", mint::WSOL, 10), ("bot", key("TOKENx"), 5)]);
        let legs = cycle_legs(mint::WSOL, 1_000, 1_010);
        assert!(detect_arb(&d, &legs, 3, &key("bot")).is_none());
    }

    #[test]
    fn arb_ignores_pool_base_gain_on_multihop_swap() {
        // The fee payer swaps TOKENx -> USDC (a swap); a pool account nets +wSOL (liquidity flow). Only
        // the fee payer is read as the arbitrageur, so the pool's base gain is not an arb.
        let d = deltas(&[
            ("fp", key("TOKENx"), -100),
            ("fp", mint::USDC, 50),
            ("pool", mint::WSOL, 24),
        ]);
        assert!(detect_arb(&d, &cycle_legs(mint::WSOL, 24, 48), 2, &key("fp")).is_none());
    }

    #[test]
    fn arb_detects_usdc_when_no_wsol_delta() {
        // A USDC-denominated arb injects no wSOL delta, so the fee payer's only nonzero net is +USDC.
        let d = deltas(&[("bot", mint::USDC, 5)]);
        let legs = cycle_legs(mint::USDC, 500, 505);
        let r = detect_arb(&d, &legs, 2, &key("bot")).expect("usdc arb");
        assert_eq!(r.profit_mint, mint::USDC);
        assert_eq!(r.profit, 5);
    }

    #[test]
    fn arb_rejects_two_nonzero_base_mints() {
        // Net +USDC but spent native SOL (a negative wSOL delta): two nonzero base mints, one negative.
        let d = deltas(&[("bot", mint::USDC, 50), ("bot", mint::WSOL, -5_000_000_000)]);
        assert!(detect_arb(&d, &cycle_legs(mint::USDC, 500, 550), 2, &key("bot")).is_none());
    }

    // ---- detect_arb: leg-flow corroboration ----

    /// The one-way funnel: legs only PRODUCE the profit mint (an external deposit swapped into it,
    /// with the fee payer keeping essentially all of the production), e.g. SOL withdrawn from a
    /// private vault and funneled through decoded USDC/USDT -> wSOL legs. Never an arb, regardless
    /// of how many legs decode.
    #[test]
    fn arb_rejects_one_way_funnel_keeping_the_production() {
        let d = deltas(&[("fp", mint::WSOL, 990)]);
        let legs = vec![
            leg(mint::USDC, 5_000, mint::WSOL, 600),
            leg(key("USDTx"), 4_000, mint::WSOL, 400),
        ];
        assert!(
            detect_arb(&d, &legs, 2, &key("fp")).is_none(),
            "a funnel keeping 99% of the production is an external deposit"
        );
    }

    /// A delta EXCEEDING the legs' production is impossible for a self-financed cycle.
    #[test]
    fn arb_rejects_delta_exceeding_leg_production() {
        let d = deltas(&[("fp", mint::WSOL, 1_100)]);
        let legs = vec![leg(mint::USDC, 5_000, mint::WSOL, 500)];
        assert!(detect_arb(&d, &legs, 2, &key("fp")).is_none());
    }

    /// An arb whose SPENDING leg failed to decode still cycles the principal back, keeping only a
    /// sliver of the production (the real captures keep <= 6%): accepted up to 1/10 of the
    /// production, refused above it.
    #[test]
    fn arb_unwitnessed_spend_accepts_a_sliver_and_refuses_the_boundary() {
        // produced 1_000; delta 100 keeps exactly 10% (10 * 100 == 1_000): accepted.
        let legs = vec![leg(key("TOKENx"), 5_000, mint::WSOL, 1_000)];
        let d = deltas(&[("fp", mint::WSOL, 100)]);
        assert!(
            detect_arb(&d, &legs, 2, &key("fp")).is_some(),
            "keeping exactly produced/10 is the accepted boundary"
        );
        // delta 101 keeps > 10%: refused.
        let d = deltas(&[("fp", mint::WSOL, 101)]);
        assert!(
            detect_arb(&d, &legs, 2, &key("fp")).is_none(),
            "keeping more than produced/10 without a witnessed spend is external principal"
        );
    }

    /// A WITNESSED spend of the profit mint (any leg consuming it) is full corroboration: the
    /// sliver rule does not apply, whatever the ratio (fees make delta < round trip on real arbs,
    /// and a partially-decoded return leg can make the ratio look arbitrary).
    #[test]
    fn arb_witnessed_spend_needs_no_sliver_rule() {
        let d = deltas(&[("fp", mint::WSOL, 990)]);
        let legs = vec![
            leg(mint::WSOL, 10_000, key("TOKENx"), 1_000),
            leg(key("TOKENx"), 1_000, mint::WSOL, 10_990),
        ];
        assert!(detect_arb(&d, &legs, 2, &key("fp")).is_some());
    }

    /// No decoded leg touches the profit mint at all: a positive delta with zero leg witness has
    /// no trade evidence behind it.
    #[test]
    fn arb_rejects_profit_with_zero_leg_witness_on_its_mint() {
        let d = deltas(&[("fp", mint::WSOL, 10)]);
        // legs decode, but only foreign mints.
        let legs = vec![
            leg(mint::USDC, 500, key("TOKENx"), 400),
            leg(key("TOKENx"), 400, mint::USDC, 505),
        ];
        assert!(detect_arb(&d, &legs, 2, &key("fp")).is_none());
        // and with NO decoded legs at all (venue-only), same refusal.
        assert!(detect_arb(&d, &[], 2, &key("fp")).is_none());
    }

    // ---- detect_simple_swap ----

    #[test]
    fn simple_swap_one_in_one_out() {
        let d = deltas(&[("user", mint::USDC, -1000), ("user", mint::WSOL, 5)]);
        let s = detect_simple_swap(&d, &signers(&[])).expect("swap");
        assert_eq!(s.mint_in, mint::USDC);
        assert_eq!(s.mint_out, mint::WSOL);
        assert_eq!((s.amount_in, s.amount_out), (1000, 5));
    }

    #[test]
    fn simple_swap_owner_differs_from_fee_payer() {
        // Credited to a routed PDA, not the fee payer: still detected.
        let d = deltas(&[
            ("routed_pda", mint::USDC, -2000),
            ("routed_pda", mint::WSOL, 9),
        ]);
        let s = detect_simple_swap(&d, &signers(&[])).expect("swap");
        assert_eq!((s.mint_in, s.mint_out), (mint::USDC, mint::WSOL));
        assert_eq!((s.amount_in, s.amount_out), (2000, 9));
    }

    #[test]
    fn simple_swap_prefers_signer_over_mm_mirror() {
        // A prop-AMM single-MM swap: the user buys token with 1000 USDC; the MM settles as an
        // exact-mirror clean owner (+1000 USDC, -5_000_000 token). base_value ties, so a bare amount_in
        // compare would pick the MM's larger token leg and reverse the swap. The MM is not a signer; the
        // user is, so the signer tie-break keeps the user's USDC -> token direction.
        let d = deltas(&[
            ("user", mint::USDC, -1000),
            ("user", key("TOKENx"), 5_000_000),
            ("mm", mint::USDC, 1000),
            ("mm", key("TOKENx"), -5_000_000),
        ]);
        let s = detect_simple_swap(&d, &signers(&["user"])).expect("swap");
        assert_eq!(
            s.mint_in,
            mint::USDC,
            "the signing user's USDC-in wins the tie"
        );
        assert_eq!(s.mint_out, key("TOKENx"));
        assert_eq!((s.amount_in, s.amount_out), (1000, 5_000_000));
    }

    #[test]
    fn simple_swap_none_for_balanced_cycle() {
        // An arb-like net (only up): not a clean one-in/one-out user swap.
        let d = deltas(&[("user", mint::WSOL, 10)]);
        assert!(detect_simple_swap(&d, &signers(&[])).is_none());
    }

    // ---- cosigner_is_trader ----

    #[test]
    fn a_cosigner_with_an_open_position_is_the_trader() {
        let (fp, user) = ("relayer", "user");
        let both = signers(&[fp, user]);
        let is_trader = |d: &[(&str, Pubkey, i128)], legs: &[SwapLeg]| {
            cosigner_is_trader(&deltas(d), legs, &both, &key(fp))
        };
        // The user sells a token and the relayer keeps a fee.
        let sale = [leg(key("TOKENx"), 1_000, mint::USDC, 500)];
        assert!(is_trader(&[(user, key("TOKENx"), -1_000)], &sale));
        // The user swaps SOL for USDC: only a base mint shows, but the route went one way.
        let to_usdc = [leg(mint::WSOL, 1_000, mint::USDC, 500)];
        assert!(is_trader(&[(user, mint::USDC, 490)], &to_usdc));
        // A cycle that splits its profit with a co-signer is still the fee payer's trade.
        let cycle = cycle_legs(mint::WSOL, 1_000, 1_010);
        assert!(!is_trader(&[(user, mint::WSOL, 5)], &cycle));
        // The same position in a pool, which does not sign, says nothing.
        assert!(!is_trader(&[("pool", key("TOKENx"), -1_000)], &sale));
    }

    // ---- without_dust ----

    #[test]
    fn only_a_sliver_of_a_round_trip_is_dust() {
        let cycle = [
            leg(mint::WSOL, 500, key("TOKENx"), 100_000),
            leg(key("TOKENx"), 99_900, mint::WSOL, 510),
        ];
        let left = |mint: Pubkey, delta: i128, legs: &[SwapLeg]| {
            !without_dust(&deltas(&[("bot", mint, delta)]), legs).is_empty()
        };
        assert!(!left(key("TOKENx"), 100, &cycle), "1/1000 is dust");
        assert!(left(key("TOKENx"), 101, &cycle), "more is a position");
        assert!(left(mint::WSOL, 1, &cycle), "a base mint is never dust");
        assert!(
            left(key("TOKENx"), 1, &cycle[..1]),
            "nor is a token only bought"
        );
    }

    // ---- exploited_token ----

    #[test]
    fn exploited_token_is_largest_flow_nonbase_mint() {
        // Two-pool wSOL -> T -> wSOL cycle: T flows through the pool vaults; the base mint is excluded.
        let d = deltas(&[
            ("bot", mint::WSOL, 10),
            ("pool1", key("TOKENx"), -1000),
            ("pool2", key("TOKENx"), 1000),
            ("pool2", mint::WSOL, 990),
        ]);
        assert_eq!(exploited_token(&d), Some(key("TOKENx")));
    }

    #[test]
    fn exploited_token_none_when_only_base_moves() {
        let d = deltas(&[("bot", mint::WSOL, 10), ("bot", key("TOKENx"), 0)]);
        assert_eq!(exploited_token(&d), None);
    }

    // ---- cross_pool_legs ----

    #[test]
    fn cross_pool_legs_counts_distinct_intermediate_pools() {
        // The intermediate token flows through two pools (one short it, the next long it), each a
        // distinct owner: two legs. The fee payer and base mints do not count.
        let d = deltas(&[
            ("pool1", key("TOKENt"), -1000),
            ("pool2", key("TOKENt"), 1000),
            ("bot", mint::WSOL, 10),
        ]);
        assert_eq!(cross_pool_legs(&d, &signers(&["bot"])), 2);
    }

    #[test]
    fn cross_pool_legs_zero_for_same_pool_or_base_only() {
        // A same-pool round trip cancels at its single vault (the token nets 0): zero legs.
        let d = deltas(&[("pool", key("TOKENt"), 0), ("bot", mint::WSOL, -10)]);
        assert_eq!(cross_pool_legs(&d, &signers(&["bot"])), 0);
        // Only a base mint moves at a non-fee-payer owner (liquidity flow): zero.
        let d = deltas(&[("pool", mint::WSOL, 50)]);
        assert_eq!(cross_pool_legs(&d, &signers(&["bot"])), 0);
    }

    // ---- owner_mint_deltas ----

    fn tb(account_index: u8, mint: Pubkey, owner: &str, pre: u64, post: u64) -> TokenBalance {
        TokenBalance {
            account_index,
            mint,
            owner: key(owner),
            pre,
            post,
        }
    }

    #[test]
    fn owner_mint_deltas_sums_an_owners_accounts() {
        // An arber holding two wSOL accounts: -100 on one, +110 on the other, nets +10 for (bot, wSOL).
        let tx = OwnedTx::new(vec![]).with_token_balances(vec![
            tb(0, mint::WSOL, "bot", 100, 0),
            tb(1, mint::WSOL, "bot", 0, 110),
        ]);
        let d = owner_mint_deltas(&tx);
        assert_eq!(d.get(&(key("bot"), mint::WSOL)), Some(&10));
    }

    /// The one-way shapes of a relayer's DLMM buy for a user (wSOL -> TOKEN) and an escrowed order
    /// (wSOL -> USD1 -> USDC -> STOCK) spend wSOL and never give it
    /// back. A cycle, a route with a hidden hop left venue-only, and a route that produces the mint
    /// without spending it are not this shape.
    #[test]
    fn a_route_that_spends_the_profit_mint_and_never_returns_it() {
        let wsol = mint::WSOL;
        let (token, usd1, xs) = (key("TOKEN"), key("USD1"), key("STOCK"));
        let relayed_buy = [leg(wsol, 45_119_343_158, token, 104_180_113_837)];
        assert!(profit_mint_spent_never_returned(&relayed_buy, &wsol));
        let order_fill = [
            leg(wsol, 891_692_913, usd1, 105_953_680),
            leg(usd1, 105_953_680, mint::USDC, 105_885_559),
            leg(mint::USDC, 105_885_559, xs, 42_735_310),
        ];
        assert!(profit_mint_spent_never_returned(&order_fill, &wsol));

        assert!(!profit_mint_spent_never_returned(
            &cycle_legs(wsol, 1_000, 1_010),
            &wsol
        ));
        let mut hidden_hop = relayed_buy.to_vec();
        let mut venue_only = leg(token, 0, wsol, 0);
        venue_only.mint_in = None;
        venue_only.mint_out = None;
        hidden_hop.push(venue_only);
        assert!(!profit_mint_spent_never_returned(&hidden_hop, &wsol));
        let sell_only = [leg(token, 1_000, wsol, 10)];
        assert!(!profit_mint_spent_never_returned(&sell_only, &wsol));
    }
}
