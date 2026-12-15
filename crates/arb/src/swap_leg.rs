//! The decoded swap-leg model and the pure analysis over a set of legs.
//!
//! A [`SwapLeg`] is a decoded swap: the pool it traded against and the actual in/out amounts, read
//! from the swap's inner SPL-token transfers by [`crate::decode::decode_swap_legs`]. Given the legs,
//! everything in this module is pure: counting distinct pools ([`distinct_pool_count`]), deciding
//! whether the legs close an arbitrage cycle ([`legs_form_closed_cycle`]), and detecting a same-pool
//! volume-making round trip ([`detect_wash`]). Amounts are raw atomic (`u64`) units.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use solana_pubkey::Pubkey;

/// One decoded swap leg: the venue, the pool it traded against (the sorted set of pool-side token
/// accounts), and the mints the pool holds. `pool` is empty when no inner transfers were attributable
/// (a decode miss); callers fall back to the program id so the leg still counts as one venue.
/// `token`/`base` are the pool's non-base and base mints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapLeg {
    pub program: Pubkey,
    pub label: &'static str,
    pub pool: Vec<Pubkey>,
    /// The pool's on-chain STATE account (the account owned by the venue's program), when derivable
    /// from the swap instruction's accounts + their on-chain writability. `None` when the source never
    /// reported writability, or no rule elected a candidate; the consumer then falls back to `pool`'s
    /// first (lowest) vault. This is display-only: `pool_key()`, `canonical_pool()`, and the
    /// wash/arb identity below stay on the vault set, never this field.
    pub pool_state: Option<Pubkey>,
    pub token: Option<Pubkey>,
    pub base: Option<Pubkey>,
    /// The mints + ACTUAL amounts of the trade, read from the inner transfers (instruction data
    /// only carries the requested amount + min-out; slippage moves the real fill).
    /// `mint_in`/`mint_out` are pool-relative: what went into the pool vs out. None / 0 on a
    /// decode miss.
    ///
    /// The amounts are the TRADER's net flow, not the pool vault's single largest transfer:
    /// `amount_in` is everything the swapper paid of `mint_in` to execute the leg (the vault
    /// pay-in PLUS the entry fees the venue routed from them to third parties, MINUS a same-mint
    /// refund the pool handed back), and `amount_out` is everything the swapper received of
    /// `mint_out` (a payout split across several transfers is summed; what the pool pays other
    /// parties on the way out never reached the swapper and stays out). So `out - in` across a
    /// cycle's legs equals the trader's real edge. For example, a PumpSwap `BuyExactQuoteIn` that
    /// moves 4_077_181 into the vault and 36_622 to fee accounts has `amount_in` = 4_113_803 (the
    /// venue's own BuyEvent figure); a Meteora DLMM `SwapExactOut2` that takes 96_353_610 and
    /// returns 65_879 unspent has `amount_in` = 96_287_731, the vault's net gain.
    pub mint_in: Option<Pubkey>,
    pub mint_out: Option<Pubkey>,
    pub amount_in: u64,
    pub amount_out: u64,
    /// The aggregator/router this leg executed THROUGH (its nearest router ancestor in the CPI tree),
    /// or None for a direct swap. Lets a consumer group each router's hops when an arb chains two
    /// routers (e.g. BisonFi via DFlow and Tessera via Jupiter in one transaction).
    pub aggregator: Option<Pubkey>,
    /// The venue's explicit protocol fee on this leg + its mint (a transfer to a third-party fee
    /// account). 0 / None for AMMs that bake the LP fee into the swap rate.
    ///
    /// Point of view: a fee charged on the ENTRY side is a DECOMPOSITION of `amount_in` (the
    /// 36_622 above is part of the 4_113_803 pay-in) - never subtract it from the
    /// amounts again. A fee charged on the EXIT side is money the pool paid third parties that
    /// never entered `amount_out` - never subtract it either. Either way, `amount_out - amount_in`
    /// already nets the fee.
    pub dex_fee: u64,
    pub dex_fee_mint: Option<Pubkey>,
}

impl SwapLeg {
    /// A stable identity for counting distinct pools: the decoded pool accounts, or the program id when
    /// the pool could not be decoded (preserves the per-program count, so distinct pool keys are never
    /// FEWER than distinct programs).
    pub fn pool_key(&self) -> Vec<Pubkey> {
        self.canonical_pool().into_owned()
    }

    /// The same identity as [`pool_key`](SwapLeg::pool_key), borrowing when possible: the decoder
    /// emits `pool` already sorted, so the per-leg clone+sort only happens for a caller-built
    /// unsorted leg.
    fn canonical_pool(&self) -> Cow<'_, [Pubkey]> {
        if self.pool.is_empty() {
            Cow::Borrowed(std::slice::from_ref(&self.program))
        } else if self.pool.is_sorted() {
            Cow::Borrowed(&self.pool)
        } else {
            // canonicalize order so a leg's key is independent of transfer ordering.
            let mut key = self.pool.clone();
            key.sort_unstable();
            Cow::Owned(key)
        }
    }
}

/// A same-pool round trip: the swapper bought AND sold one token on a SINGLE pool within one
/// transaction, netting ~0 on the token, purely to manufacture volume (often the pool owner pumping
/// reported activity). Never an arbitrage (a real arb crosses >= 2 pools).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WashSignal {
    /// The round-tripped non-base token mint, when resolvable.
    pub token: Option<Pubkey>,
    /// The base mint the round trip cycled (wSOL / USDC / ...), when resolvable.
    pub base: Option<Pubkey>,
    /// The single pool the round trip ran on (sorted pool-side accounts).
    pub pool: Vec<Pubkey>,
    /// The pool's on-chain STATE account, when one of the round trip's legs derived it (see
    /// [`SwapLeg::pool_state`]). `None` when no leg derived one. Every leg in a wash trades the same
    /// pool (`detect_wash` requires `pools.len() == 1`), so they agree on this when any of them has it.
    pub pool_state: Option<Pubkey>,
    /// Number of swap legs on that pool (>= 2).
    pub leg_count: u32,
}

/// Number of distinct pools across all decoded swap legs (each leg keyed by its pool, or its program id
/// on a decode miss). This is the leg count the arb heuristic should use.
pub fn distinct_pool_count(legs: &[SwapLeg]) -> usize {
    legs.iter()
        .map(SwapLeg::canonical_pool)
        .collect::<HashSet<_>>()
        .len()
}

/// Whether the decoded swap legs form a CLOSED cycle: every leg has both mints decoded and the multiset
/// of `mint_in` equals the multiset of `mint_out`, so every token produced by some leg is consumed by
/// another (the arb starts and ends in the same base mint(s), netting only the profit). True only when
/// the decoded legs ALONE account for the whole round trip. A single open swap, or a cycle with a HIDDEN
/// hop that emits no swap leg (a native-SOL leg, or a money-market conversion), leaves a token
/// produced-but-not-consumed, so it returns false - the caller then falls back to the cross-pool
/// delta-spread heuristic.
pub fn legs_form_closed_cycle(legs: &[SwapLeg]) -> bool {
    if legs.is_empty() {
        return false;
    }
    let mut ins: HashMap<Pubkey, u32> = HashMap::new();
    let mut outs: HashMap<Pubkey, u32> = HashMap::new();
    for leg in legs {
        match (leg.mint_in, leg.mint_out) {
            (Some(i), Some(o)) => {
                *ins.entry(i).or_default() += 1;
                *outs.entry(o).or_default() += 1;
            }
            // a venue-only / undecoded leg: the cycle is not fully decoded from the legs.
            _ => return false,
        }
    }
    ins == outs
}

/// Detect a same-pool round trip (volume making): two or more swap legs that all traded against a SINGLE
/// pool. The caller must have already ruled out an arbitrage (a real arb crosses >= 2 pools, so it
/// cannot collapse to one here). The round-tripped token is the pool's non-base mint.
pub fn detect_wash(legs: &[SwapLeg]) -> Option<WashSignal> {
    if legs.len() < 2 {
        return None;
    }
    let pools: HashSet<Cow<'_, [Pubkey]>> = legs.iter().map(SwapLeg::canonical_pool).collect();
    if pools.len() != 1 {
        return None;
    }
    // require a real decoded pool (not just a program-id fallback): otherwise two undecoded legs of the
    // same program would look like a round trip without evidence they share a pool.
    if legs.iter().all(|l| l.pool.is_empty()) {
        return None;
    }
    Some(WashSignal {
        token: legs.iter().find_map(|l| l.token),
        base: legs.iter().find_map(|l| l.base),
        pool: legs[0].pool_key(),
        pool_state: legs.iter().find_map(|l| l.pool_state),
        leg_count: legs.len() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `Pubkey` filled with byte `n`, for compact test fixtures.
    fn pk(n: u8) -> Pubkey {
        Pubkey::new_from_array([n; 32])
    }

    fn leg(program: Pubkey, pool: Vec<Pubkey>) -> SwapLeg {
        SwapLeg {
            program,
            label: "pumpswap",
            pool,
            pool_state: None,
            token: None,
            base: None,
            mint_in: None,
            mint_out: None,
            amount_in: 0,
            amount_out: 0,
            aggregator: None,
            dex_fee: 0,
            dex_fee_mint: None,
        }
    }

    #[test]
    fn pool_key_falls_back_to_program_on_decode_miss() {
        let l = leg(pk(7), vec![]);
        assert_eq!(l.pool_key(), vec![pk(7)]);
        let l2 = leg(pk(7), vec![pk(2), pk(1)]);
        assert_eq!(l2.pool_key(), vec![pk(1), pk(2)]); // canonicalized
    }

    #[test]
    fn distinct_pool_count_splits_same_program_pools() {
        let prog = pk(3);
        let legs = vec![
            leg(prog, vec![pk(10), pk(11)]),
            leg(prog, vec![pk(20), pk(21)]),
        ];
        assert_eq!(distinct_pool_count(&legs), 2); // same program, two pools -> 2 (arb fix)
        let round_trip = vec![
            leg(prog, vec![pk(10), pk(11)]),
            leg(prog, vec![pk(11), pk(10)]),
        ];
        assert_eq!(distinct_pool_count(&round_trip), 1); // same pool both legs -> 1 (volume)
    }

    #[test]
    fn closed_cycle_only_when_decoded_legs_complete_the_round_trip() {
        let (base, mid, mid2) = (pk(1), pk(2), pk(3));
        let with = |mi: Pubkey, mo: Pubkey| {
            let mut l = leg(pk(9), vec![pk(50)]);
            l.mint_in = Some(mi);
            l.mint_out = Some(mo);
            l
        };
        assert!(legs_form_closed_cycle(&[with(base, mid), with(mid, base)]));
        assert!(legs_form_closed_cycle(&[
            with(base, mid),
            with(mid, mid2),
            with(mid2, base)
        ]));
        // an open swap (base -> token only) is not a closed cycle.
        assert!(!legs_form_closed_cycle(&[with(base, mid)]));
        // a venue-only (undecoded-mint) leg leaves the cycle not-fully-decoded.
        assert!(!legs_form_closed_cycle(&[leg(pk(9), vec![pk(50)])]));
        assert!(!legs_form_closed_cycle(&[]));
    }

    /// Property test for the closed-cycle detector: closed-ness is the multiset equality mint_in ==
    /// mint_out, which is ORDER-INDEPENDENT (a multi-router arb stores its legs out of execution order).
    /// Sweep n-cycles (n in 2..=12), shuffle the legs, and assert: a complete cycle is closed in any
    /// order; dropping one hop opens it; any undecoded leg opens it.
    #[test]
    fn closed_cycle_is_order_independent_across_random_sizes_and_shuffles() {
        let with = |mi: Pubkey, mo: Pubkey| {
            let mut l = leg(pk(9), vec![pk(50)]);
            l.mint_in = Some(mi);
            l.mint_out = Some(mo);
            l
        };
        let mut seed: u64 = 0xC2B2AE3D27D4EB4F;
        let mut rng = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for n in 2u8..=12 {
            let mints: Vec<Pubkey> = (0..n).map(pk).collect();
            let mut cyc: Vec<SwapLeg> = (0..n as usize)
                .map(|i| with(mints[i], mints[(i + 1) % n as usize]))
                .collect();
            // Fisher-Yates shuffle with the seeded rng: closed-ness must be permutation-invariant.
            for i in (1..cyc.len()).rev() {
                let j = (rng() % (i as u64 + 1)) as usize;
                cyc.swap(i, j);
            }
            assert!(
                legs_form_closed_cycle(&cyc),
                "a shuffled complete {n}-cycle must be closed"
            );
            let mut open = cyc.clone();
            open.remove((rng() as usize) % open.len());
            assert!(
                !legs_form_closed_cycle(&open),
                "a {n}-cycle missing one hop must be open"
            );
            let mut undec = cyc.clone();
            undec.push(leg(pk(9), vec![pk(51)])); // mint_in / mint_out default to None
            assert!(
                !legs_form_closed_cycle(&undec),
                "an undecoded leg must force the {n}-cycle open"
            );
        }
    }

    #[test]
    fn detect_wash_only_on_a_single_real_pool_round_trip() {
        let prog = pk(3);
        // two legs on ONE decoded pool -> wash.
        let mut a = leg(prog, vec![pk(10), pk(11)]);
        a.token = Some(pk(90));
        a.base = Some(pk(91));
        let b = leg(prog, vec![pk(11), pk(10)]); // same pool (canonicalized)
        let w = detect_wash(&[a.clone(), b.clone()]).expect("same-pool round trip is a wash");
        assert_eq!(w.pool, vec![pk(10), pk(11)]);
        assert_eq!(w.leg_count, 2);
        assert_eq!(w.token, Some(pk(90)));
        assert_eq!(w.base, Some(pk(91)));
        assert_eq!(w.pool_state, None, "neither leg derived a state account");

        // when a leg carries pool_state, the signal picks it up (every leg trades the same pool).
        let mut c = b.clone();
        c.pool_state = Some(pk(70));
        let w = detect_wash(&[a, c]).expect("same-pool round trip is a wash");
        assert_eq!(w.pool_state, Some(pk(70)));

        // two DISTINCT pools is an arb shape, not a wash.
        assert!(
            detect_wash(&[
                leg(prog, vec![pk(10), pk(11)]),
                leg(prog, vec![pk(20), pk(21)])
            ])
            .is_none()
        );
        // a single leg is not a round trip.
        assert!(detect_wash(&[leg(prog, vec![pk(10), pk(11)])]).is_none());
        // two UNDECODED (program-fallback) legs share no evidence of one pool.
        assert!(detect_wash(&[leg(prog, vec![]), leg(prog, vec![])]).is_none());
    }
}
