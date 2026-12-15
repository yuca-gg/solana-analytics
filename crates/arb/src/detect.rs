//! Reads one transaction from end to end: its swap legs, and whether they are an arbitrage, a wash
//! trade or neither.

use std::collections::BTreeSet;

use solana_pubkey::Pubkey;

use crate::arb::{
    MIN_ARB_LEGS, cosigner_is_trader, cross_pool_legs, detect_arb, detect_simple_swap,
    exploited_token, keeps_one_way_output, leg_flow, owner_mint_deltas,
    profit_mint_spent_never_returned, route_gain, without_dust,
};
use crate::constants::mint::WSOL;
use crate::decode::{
    decode_swap_legs, fill_pumpfun_from_events, is_position_change, multi_venue_owners,
};
use crate::sol;
use crate::spl::{is_token_program, transfer_move};
use crate::swap_leg::{
    SwapLeg, WashSignal, detect_wash, distinct_pool_count, legs_form_closed_cycle,
};
use crate::tx::{TokenBalance, TxMeta};

/// An atomic arbitrage: a route across two or more pools that ended with more of a base mint than
/// it started with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arb {
    /// What the route gained, in `profit_mint`'s atomic units, before the network fee and the
    /// landing tips.
    pub profit: u64,
    /// The base mint the route started and ended in.
    pub profit_mint: Pubkey,
    /// The token it traded, or `None` when only base mints moved.
    pub token: Option<Pubkey>,
}

/// What the swaps of a transaction amount to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Arb(Arb),
    /// Trades in and out of one pool.
    Wash(WashSignal),
    /// Ordinary swaps, or none.
    Other,
}

/// What [`detect`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    /// The swaps in execution order.
    pub legs: Vec<SwapLeg>,
    pub kind: Kind,
}

/// Decode the swaps of a transaction and say what they are. A failed transaction moved nothing, so
/// it has no legs.
pub fn detect(tx: &impl TxMeta) -> Detection {
    let Some(payer) = tx.fee_payer().filter(|_| !tx.failed()) else {
        return Detection {
            legs: Vec::new(),
            kind: Kind::Other,
        };
    };
    let mut legs = decode_swap_legs(tx, payer);
    let mut deltas = owner_mint_deltas(tx);
    let payer_sol = sol::payer_lamports(tx, payer);
    let landing_cost = sol::landing_cost(tx, payer);
    *deltas.entry((*payer, WSOL)).or_default() += payer_sol + landing_cost;

    let signers: BTreeSet<Pubkey> = tx.signers().iter().copied().collect();
    fill_pumpfun_from_events(&mut legs, tx.log_messages());
    // A router that moves one swap through its own accounts hides the amounts from the leg. They
    // are then the trader's own change.
    if let [leg] = legs.as_mut_slice()
        && leg.mint_in.is_none()
        && let Some(swap) = detect_simple_swap(&deltas, &signers)
    {
        leg.mint_in = Some(swap.mint_in);
        leg.mint_out = Some(swap.mint_out);
        leg.amount_in = swap.amount_in;
        leg.amount_out = swap.amount_out;
    }

    let kind = match arb_profit(tx, payer, &legs, &deltas, &signers, landing_cost) {
        Some((profit, profit_mint)) => Kind::Arb(Arb {
            profit,
            profit_mint,
            token: exploited_token(&deltas),
        }),
        None => detect_wash(&legs).map_or(Kind::Other, Kind::Wash),
    };
    Detection { legs, kind }
}

type Deltas = std::collections::BTreeMap<(Pubkey, Pubkey), i128>;

/// Whether a leg's input went straight into the pool from the wallet that had it. The wallet ends
/// with less of the token, like a pool that sold it in a hop we did not decode, but what such a pool
/// sells reaches the next one through the trader.
fn sold_by_its_holder(tx: &impl TxMeta, payer: &Pubkey, legs: &[SwapLeg], net: &Deltas) -> bool {
    let balance = |account| {
        tx.token_balances()
            .iter()
            .find(|t| t.account_index == account)
    };
    let change = |t: &TokenBalance| net.get(&(t.owner, t.mint)).copied().unwrap_or(0);
    sol::instructions(tx)
        .filter(|(program, _)| is_token_program(program))
        .filter_map(|(_, ix)| transfer_move(&ix.data, &ix.accounts))
        .filter_map(|(from, to, amount)| Some((balance(from)?, balance(to)?, amount)))
        .any(|(from, to, amount)| {
            from.owner != *payer
                && to.owner != *payer
                && change(from) < 0
                && change(to) > 0
                && legs
                    .iter()
                    .any(|leg| leg.mint_in == Some(from.mint) && leg.amount_in == amount)
        })
}

/// Whether the legs are the swap of a wallet that a program trades for: it paid the mint they only
/// spent and got the mint they only produced. What the fee payer gained is then its pay for sending
/// the swap. A pool gains what it is paid, and a router that the trade passes through ends with
/// neither.
fn program_wallet_swapped(
    tx: &impl TxMeta,
    payer: &Pubkey,
    legs: &[SwapLeg],
    net: &Deltas,
) -> bool {
    let traders = multi_venue_owners(tx, payer);
    let (mut paid, mut got) = (BTreeSet::new(), BTreeSet::new());
    for ((owner, mint), delta) in net.iter().filter(|((owner, _), _)| traders.contains(owner)) {
        match leg_flow(legs, mint) {
            (1.., 0) if *delta < 0 => paid.insert(owner),
            (0, 1..) if *delta > 0 => got.insert(owner),
            _ => false,
        };
    }
    !paid.is_disjoint(&got)
}

/// The profit and its mint, if the legs are an arbitrage.
fn arb_profit(
    tx: &impl TxMeta,
    payer: &Pubkey,
    legs: &[SwapLeg],
    deltas: &Deltas,
    signers: &BTreeSet<Pubkey>,
    landing_cost: i128,
) -> Option<(u64, Pubkey)> {
    let closed = legs_form_closed_cycle(legs);
    let pools = if closed {
        distinct_pool_count(legs)
    } else {
        // A hop that did not decode leaves the cycle open; its pool still held the token.
        distinct_pool_count(legs).max(cross_pool_legs(deltas, signers))
    };
    if legs.is_empty() || pools < MIN_ARB_LEGS {
        return None;
    }
    let net = without_dust(deltas, legs);
    if cosigner_is_trader(&net, legs, signers, payer)
        || sol::instructions(tx).any(|(program, ix)| is_position_change(program, &ix.data))
    {
        return None;
    }

    if distinct_pool_count(legs) < MIN_ARB_LEGS && sold_by_its_holder(tx, payer, legs, &net) {
        return None;
    }

    // The fee payer's gain is all the arb made, unless it sent some on to another wallet.
    let own = detect_arb(&net, legs, pools, payer);
    let forward = sol::forward(tx, payer);
    let (profit, mint) = match (own, forward) {
        (None, None) => return None,
        (Some(own), None) => (own.profit, own.profit_mint),
        (own, Some(forward)) => {
            let sent = i128::from(forward.amount);
            let held = |mint: &Pubkey| deltas.get(&(*payer, *mint)).copied().unwrap_or(0);
            let kept = held(&forward.mint);
            let kept_no_sol = held(&WSOL) - landing_cost <= 0;
            let cycle = route_gain(legs, &forward.mint);
            let loan_fee = sol::loan_fee(tx, payer, &forward.mint).map(|fee| fee as i128);
            match (own, loan_fee) {
                // The rest of the gain stayed with the fee payer, often just what repays its fee.
                (Some(own), _) if own.profit_mint == forward.mint && kept_no_sol => {
                    (own.profit + sent, own.profit_mint)
                }
                (Some(own), Some(_))
                    if own.profit_mint == forward.mint
                        && cycle.is_some_and(|gain| own.profit + sent <= gain) =>
                {
                    (own.profit + sent, own.profit_mint)
                }
                // A loan's cycle starts and ends in the loan's mint.
                (Some(own), Some(_)) if own.profit_mint != forward.mint => (sent, forward.mint),
                (Some(own), _) => (own.profit, own.profit_mint),
                (None, Some(fee)) if kept_no_sol => {
                    let gain = sent + kept.max(0);
                    let gain = cycle.map_or(gain, |cycle| gain.min(cycle - fee));
                    (gain, forward.mint)
                }
                _ => return None,
            }
        }
    };
    // The route made no more than its legs show. Anything above that reached the fee payer for
    // another reason, such as a program that pays back its network fee.
    let profit = route_gain(legs, &mint).map_or(profit, |gain| profit.min(gain));
    let profit = u64::try_from(profit).ok().filter(|profit| *profit > 0)?;
    let delivered = forward
        .filter(|forward| forward.mint == mint)
        .map_or(0, |forward| forward.amount);
    // A route that delivered its output to somebody is their swap, whatever the fee payer kept.
    if keeps_one_way_output(legs, &mint, u128::from(profit.max(delivered)))
        || profit_mint_spent_never_returned(legs, &mint)
        || program_wallet_swapped(tx, payer, legs, &net)
    {
        return None;
    }
    Some((profit, mint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::mint::USDC;
    use crate::constants::token_program::SPL_TOKEN;
    use crate::tx::{Instruction, OwnedTx};

    fn key(n: u8) -> Pubkey {
        Pubkey::new_from_array([n; 32])
    }

    const PAYER: Pubkey = Pubkey::new_from_array([1; 32]);
    const TOKEN: Pubkey = Pubkey::new_from_array([2; 32]);

    fn leg(pool: u8, (mint_in, amount_in): (Pubkey, u64), out: (Pubkey, u64)) -> SwapLeg {
        SwapLeg {
            program: key(90),
            label: "test",
            pool: vec![key(pool)],
            pool_state: None,
            token: Some(TOKEN),
            base: None,
            mint_in: Some(mint_in),
            mint_out: Some(out.0),
            amount_in,
            amount_out: out.1,
            aggregator: None,
            dex_fee: 0,
            dex_fee_mint: None,
        }
    }

    fn round_trip(mint: Pubkey, spent: u64, back: u64) -> [SwapLeg; 2] {
        [
            leg(10, (mint, spent), (TOKEN, 1_000)),
            leg(11, (TOKEN, 1_000), (mint, back)),
        ]
    }

    /// `kept` is what the fee payer ended with. `landing_cost` is zero.
    fn profit(tx: &OwnedTx, legs: &[SwapLeg], kept: &[(Pubkey, i128)]) -> Option<(u64, Pubkey)> {
        let deltas: Deltas = kept.iter().map(|(m, d)| ((PAYER, *m), *d)).collect();
        arb_profit(tx, &PAYER, legs, &deltas, &BTreeSet::from([PAYER]), 0)
    }

    /// The payer sends `amount` to a wallet, after a loan of `lent` that it pays back in full.
    fn loan_and_forward(mint: Pubkey, lent: u64, amount: u64) -> OwnedTx {
        let (wallet, lender) = (key(20), key(21));
        // 0 payer, 1 token program, then the token accounts of payer, wallet and lender.
        let transfer = |from: u8, to: u8, amount: u64| Instruction {
            program_id_index: 1,
            accounts: vec![from, to, 0],
            data: [&[3][..], &amount.to_le_bytes()].concat(),
        };
        let balance = |account_index, owner, pre, post| TokenBalance {
            account_index,
            mint,
            owner,
            pre,
            post,
        };
        let mut moves = vec![transfer(2, 3, amount)];
        if lent > 0 {
            moves.insert(0, transfer(4, 2, lent));
            moves.push(transfer(2, 4, lent));
        }
        OwnedTx::new(vec![PAYER, SPL_TOKEN, key(30), key(31), key(32)])
            .with_top_level(moves)
            .with_token_balances(vec![
                balance(2, PAYER, 0, 0),
                balance(3, wallet, 0, amount),
                balance(4, lender, lent, lent),
            ])
    }

    #[test]
    fn profit_is_what_the_payer_kept_up_to_what_the_route_made() {
        let tx = OwnedTx::new(vec![PAYER]);
        let legs = round_trip(WSOL, 10_000, 10_100);
        assert_eq!(profit(&tx, &legs, &[(WSOL, 80)]), Some((80, WSOL)));
        assert_eq!(profit(&tx, &legs, &[(WSOL, 5_000)]), Some((100, WSOL)));
        assert_eq!(profit(&tx, &legs, &[(WSOL, -1)]), None);
        assert_eq!(profit(&tx, &legs[..1], &[(WSOL, 80)]), None, "one pool");
        assert_eq!(profit(&tx, &[], &[(WSOL, 80)]), None);
    }

    #[test]
    fn profit_sent_to_another_wallet_still_counts() {
        let legs = [
            leg(10, (USDC, 10_000), (WSOL, 1_000)),
            leg(11, (WSOL, 945), (USDC, 10_100)),
        ];
        // All of it, and the payer kept some of the SOL in between, which covers its fee.
        let tx = loan_and_forward(USDC, 10_000, 100);
        assert_eq!(profit(&tx, &legs, &[(WSOL, 55)]), Some((100, USDC)));
        // All of it, and nothing else.
        assert_eq!(profit(&tx, &legs, &[]), Some((100, USDC)));
        // No loan and nothing kept: the payer's own money, no evidence of a gain.
        let tx = loan_and_forward(USDC, 0, 100);
        assert_eq!(profit(&tx, &legs, &[]), None);
    }

    #[test]
    fn a_sale_delivered_to_its_owner_is_not_an_arb() {
        // Two pools sell a token for 10,000 lamports. The payer keeps 500 for sending it.
        let legs = [
            leg(10, (TOKEN, 600), (WSOL, 6_000)),
            leg(11, (TOKEN, 400), (WSOL, 4_000)),
        ];
        let tx = loan_and_forward(WSOL, 0, 9_500);
        assert_eq!(profit(&tx, &legs, &[(WSOL, 500)]), None);
    }
}
