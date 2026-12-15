//! What the detector found, as text.

use std::collections::BTreeMap;

use solana_analytics_arb::{Kind, SwapLeg, constants::mint, detect, programs::aggregator};
use solana_pubkey::Pubkey;

use crate::answer::Transaction;

/// The base mints by name. Other tokens have no name on the chain's own records we read.
const NAMES: [(Pubkey, &str); 5] = [
    (mint::WSOL, "SOL"),
    (mint::USDC, "USDC"),
    (mint::USDT, "USDT"),
    (mint::USD1, "USD1"),
    (mint::USDS, "USDS"),
];

fn name(mint: &Pubkey) -> Option<&'static str> {
    NAMES.iter().find(|(m, _)| m == mint).map(|(_, name)| *name)
}

pub fn transaction(t: &Transaction) -> String {
    let found = detect(&t.tx);
    let mut out = vec![format!("Transaction {}", t.signature)];
    out.push(match &found.kind {
        _ if t.tx.failed => "Failed on chain: it moved nothing".into(),
        Kind::Arb(arb) => {
            let profit = amount(t, u128::from(arb.profit), &arb.profit_mint);
            let token = arb
                .token
                .map_or_else(String::new, |m| format!("\nToken   {m}"));
            format!("Arbitrage\nProfit  {profit}, before network fee and tips{token}")
        }
        Kind::Wash(wash) => {
            let token = wash
                .token
                .map_or_else(String::new, |m| format!("\nToken   {m}"));
            format!("Wash trade, not an arbitrage: it traded in and out of one pool{token}")
        }
        Kind::Other if found.legs.is_empty() => "Not an arbitrage: it has no swap".into(),
        Kind::Other => "Not an arbitrage".into(),
    });
    if !found.legs.is_empty() {
        out.push("Swaps".into());
    }
    let dex_width = found.legs.iter().map(|l| l.label.len()).max().unwrap_or(0);
    for (i, leg) in found.legs.iter().enumerate() {
        let trade = match (leg.mint_in, leg.mint_out) {
            (Some(mint_in), Some(mint_out)) => format!(
                "{} -> {}",
                amount(t, u128::from(leg.amount_in), &mint_in),
                amount(t, u128::from(leg.amount_out), &mint_out)
            ),
            _ => "amounts not decoded".into(),
        };
        let router = leg
            .aggregator
            .as_ref()
            .and_then(aggregator)
            .map_or_else(String::new, |router| format!("  (through {})", router.name));
        out.push(format!(
            "{:>3}  {:dex_width$}  {trade}{router}",
            i + 1,
            leg.label
        ));
    }
    if matches!(found.kind, Kind::Arb(_)) && found.legs.len() < 2 {
        out.push("     and another pool, on a DEX this program does not decode".into());
    }
    out.join("\n")
}

pub fn block(txs: &[Transaction]) -> String {
    let mut out = Vec::new();
    let mut profits: BTreeMap<Pubkey, u128> = BTreeMap::new();
    let (mut with_swaps, mut washes) = (0, 0);
    for t in txs {
        let found = detect(&t.tx);
        with_swaps += usize::from(!found.legs.is_empty());
        washes += usize::from(matches!(found.kind, Kind::Wash(_)));
        let Kind::Arb(arb) = found.kind else {
            continue;
        };
        *profits.entry(arb.profit_mint).or_default() += u128::from(arb.profit);
        out.push(format!(
            "{}  {}  {}  {}",
            t.signature,
            amount(t, u128::from(arb.profit), &arb.profit_mint),
            route(&found.legs),
            arb.token
                .map_or_else(|| "-".into(), |token| token.to_string()),
        ));
    }
    let arbs = out.len();
    if arbs > 0 {
        out.insert(0, "SIGNATURE  PROFIT  ROUTE  TOKEN".into());
        out.push(String::new());
    }
    out.push(format!(
        "{} transactions, {with_swaps} with swaps: {arbs} arbitrages, {washes} wash trades",
        txs.len()
    ));
    if arbs > 0 {
        let totals: Vec<String> = profits
            .iter()
            .map(|(mint, &profit)| {
                format!("{} {}", decimal(profit, base_decimals(mint)), label(mint))
            })
            .collect();
        out.push(format!(
            "Total profit {}, before network fees and tips",
            totals.join(" + ")
        ));
    }
    out.join("\n")
}

fn route(legs: &[SwapLeg]) -> String {
    legs.iter().map(|l| l.label).collect::<Vec<_>>().join(" > ")
}

/// SOL has 9 decimals and the dollar mints 6, also in a transaction that lists no balance of them.
fn base_decimals(mint: &Pubkey) -> u32 {
    if *mint == mint::WSOL { 9 } else { 6 }
}

fn label(mint: &Pubkey) -> String {
    name(mint).map_or_else(
        || {
            let key = mint.to_string();
            format!("{}..{}", &key[..4], &key[key.len() - 4..])
        },
        str::to_owned,
    )
}

fn amount(t: &Transaction, units: u128, mint: &Pubkey) -> String {
    let decimals = match name(mint) {
        Some(_) => Some(base_decimals(mint)),
        None => t.decimals.get(mint).copied(),
    };
    match decimals {
        Some(decimals) => format!("{} {}", decimal(units, decimals), label(mint)),
        None => format!("{units} units of {}", label(mint)),
    }
}

/// Atomic units as a decimal number, exactly.
fn decimal(units: u128, decimals: u32) -> String {
    let width = decimals as usize + 1;
    let digits = format!("{units:0>width$}");
    let (whole, fraction) = digits.split_at(digits.len() - decimals as usize);
    match fraction.trim_end_matches('0') {
        "" => whole.to_owned(),
        fraction => format!("{whole}.{fraction}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_are_exact() {
        assert_eq!(decimal(81_974, 9), "0.000081974");
        assert_eq!(decimal(1_500_000, 6), "1.5");
        assert_eq!(decimal(7, 0), "7");
        assert_eq!(decimal(0, 9), "0");
        assert_eq!(
            decimal(u128::from(u64::MAX), 9),
            "18446744073.709551615",
            "past what a float holds"
        );
    }
}
