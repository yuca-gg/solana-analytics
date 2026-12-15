//! The SOL side of a transaction, which token balances do not show: what the fee payer's lamports
//! moved by trading, and the money it sent on to another wallet.

use std::collections::{BTreeMap, BTreeSet};

use solana_pubkey::Pubkey;

use crate::constants::mint::{WSOL, is_base_mint};
use crate::constants::program::{PUMP_FUN, PUMPSWAP_AMM};
use crate::dex::is_dex;
use crate::spl::{self, is_token_program, transfer_move};
use crate::tip_accounts::is_tip_account;
use crate::tx::{Instruction, TokenBalance, TxMeta};

const SYSTEM_PROGRAM: Pubkey = Pubkey::from_str_const("11111111111111111111111111111111");

/// `sha256("global:close_user_volume_accumulator")[..8]`, on pump.fun and PumpSwap. It closes the
/// trader's volume account and returns its rent. Accounts: `[user, accumulator, ..]`.
const CLOSE_VOLUME_ACCUMULATOR: [u8; 8] = [249, 69, 164, 218, 150, 103, 84, 138];

/// Every instruction in execution order, with the program it calls.
pub(crate) fn instructions(tx: &impl TxMeta) -> impl Iterator<Item = (&Pubkey, &Instruction)> {
    tx.top_level_instructions()
        .iter()
        .enumerate()
        .flat_map(|(i, top)| {
            let inner = tx
                .inner_instructions()
                .iter()
                .filter(move |inner| usize::from(inner.parent_index) == i);
            std::iter::once(top).chain(inner.map(|inner| &inner.instruction))
        })
        .filter_map(|ix| Some((tx.key_at(ix.program_id_index)?, ix)))
}

/// A System `Transfer` as `(from, to, lamports)`.
fn system_transfer<'a>(
    tx: &'a impl TxMeta,
    program: &Pubkey,
    ix: &Instruction,
) -> Option<(&'a Pubkey, &'a Pubkey, u64)> {
    let lamports = ix.data.strip_prefix(&[2, 0, 0, 0])?.try_into().ok()?;
    (*program == SYSTEM_PROGRAM).then_some(())?;
    Some((
        tx.key_at(*ix.accounts.first()?)?,
        tx.key_at(*ix.accounts.get(1)?)?,
        u64::from_le_bytes(lamports),
    ))
}

/// The network fee and the landing tips the fee payer paid. They are the price of landing the
/// transaction, not part of the trade.
pub(crate) fn landing_cost(tx: &impl TxMeta, payer: &Pubkey) -> i128 {
    let tips: i128 = instructions(tx)
        .filter_map(|(program, ix)| system_transfer(tx, program, ix))
        .filter(|(from, to, _)| *from == payer && is_tip_account(to))
        .map(|(_, _, lamports)| i128::from(lamports))
        .sum();
    i128::from(tx.fee()) + tips
}

/// The change of the fee payer's lamports, without the rent it got back from accounts closed in
/// this transaction: that is its own deposit, not a gain.
pub(crate) fn payer_lamports(tx: &impl TxMeta, payer: &Pubkey) -> i128 {
    let (pre, post) = tx.account_balances().first().copied().unwrap_or_default();
    i128::from(post) - i128::from(pre) - returned_rent(tx, payer)
}

fn returned_rent(tx: &impl TxMeta, payer: &Pubkey) -> i128 {
    let closed: BTreeSet<u8> = instructions(tx)
        .filter_map(|(program, ix)| {
            let (account, destination) = if is_token_program(program) {
                spl::close_account(&ix.data, &ix.accounts)?
            } else if (*program == PUMPSWAP_AMM || *program == PUMP_FUN)
                && ix.data == CLOSE_VOLUME_ACCUMULATOR
            {
                (*ix.accounts.get(1)?, *ix.accounts.first()?)
            } else {
                return None;
            };
            (tx.key_at(destination) == Some(payer)).then_some(account)
        })
        .collect();
    closed
        .into_iter()
        .filter_map(|account| {
            let (pre, post) = *tx.account_balances().get(usize::from(account))?;
            // A wSOL account holds its rent and the wrapped SOL. Only the rent is a deposit.
            let (wrapped_pre, wrapped_post) = tx
                .token_balances()
                .iter()
                .find(|t| t.account_index == account && t.mint == WSOL)
                .map_or((0, 0), |t| (t.pre, t.post));
            let rent = pre.saturating_sub(wrapped_pre);
            let left = post.saturating_sub(wrapped_post);
            Some(i128::from(rent.saturating_sub(left)))
        })
        .sum()
}

/// Base-mint money the fee payer sent to a wallet that only received.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Forward {
    pub mint: Pubkey,
    pub amount: u64,
}

/// The largest amount of a base mint the fee payer sent to another wallet. SOL transfers come
/// first; a token transfer counts only if there is none.
///
/// The receiver must look like a plain wallet. It is not an account that a DEX instruction names
/// (that payment is the trade itself), not a tip account, and it gave the fee payer no base mint.
/// For a token transfer it also sent no token at all and the fee payer kept nothing of that mint:
/// otherwise the receiver can be the input vault of a pool that pays out of another vault.
pub(crate) fn forward(tx: &impl TxMeta, payer: &Pubkey) -> Option<Forward> {
    let token_accounts: BTreeMap<u8, &TokenBalance> = tx
        .token_balances()
        .iter()
        .map(|t| (t.account_index, t))
        .collect();
    // (receiving wallet, receiving account, what it got)
    let mut sol_sent: Vec<(Pubkey, Pubkey, Forward)> = Vec::new();
    let mut tokens_sent: Vec<(Pubkey, Pubkey, Forward)> = Vec::new();
    let mut opened: BTreeSet<Pubkey> = BTreeSet::new();
    let mut traders: BTreeSet<Pubkey> = BTreeSet::new();
    let mut token_senders: BTreeSet<Pubkey> = BTreeSet::new();
    for (program, ix) in instructions(tx) {
        if is_dex(program) {
            traders.extend(ix.accounts.iter().filter_map(|&i| tx.key_at(i)));
        }
        if is_token_program(program) {
            // A token account opened and closed here is in no balance list.
            opened.extend(
                spl::opened_account(&ix.data, &ix.accounts).and_then(|account| tx.key_at(account)),
            );
            let Some((from, to, amount)) = transfer_move(&ix.data, &ix.accounts) else {
                continue;
            };
            let Some(from) = token_accounts.get(&from) else {
                continue;
            };
            token_senders.insert(from.owner);
            let (Some(account), Some(to)) = (tx.key_at(to), token_accounts.get(&to)) else {
                continue;
            };
            let mint = to.mint;
            if !is_base_mint(&mint) {
                continue;
            }
            if from.owner == *payer && to.owner != *payer {
                tokens_sent.push((to.owner, *account, Forward { mint, amount }));
            } else if from.owner != *payer && to.owner == *payer {
                traders.insert(from.owner);
            }
        } else if let Some((from, to, amount)) = system_transfer(tx, program, ix)
            && from == payer
            && to != payer
        {
            sol_sent.push((*to, *to, Forward { mint: WSOL, amount }));
        }
    }
    opened.extend(token_accounts.keys().filter_map(|&i| tx.key_at(i)));
    sol_sent.retain(|(to, _, _)| !opened.contains(to));
    tokens_sent.retain(|(to, _, sent)| {
        let kept: i128 = tx
            .token_balances()
            .iter()
            .filter(|t| t.owner == *payer && t.mint == sent.mint)
            .map(TokenBalance::delta)
            .sum();
        kept <= 0 && !token_senders.contains(to)
    });
    let largest = |sent: Vec<(Pubkey, Pubkey, Forward)>| {
        sent.into_iter()
            .filter(|(to, account, sent)| {
                sent.amount > 0
                    && !is_tip_account(to)
                    && !traders.contains(to)
                    && !traders.contains(account)
            })
            .map(|(_, _, sent)| sent)
            .max_by_key(|sent| sent.amount)
    };
    largest(sol_sent).or_else(|| largest(tokens_sent))
}

/// A lender may keep at most 1/this of a loan as its fee.
const MAX_LOAN_FEE_DENOM: u128 = 100;

/// The fee of a flash loan of `mint`, or `None` without one. A loan is an account owner that gave
/// the fee payer `mint` before it got any from it, got it back with at most 1% more, and held that
/// much to lend. A pool does not fit: what it pays and what it takes are different mints.
pub(crate) fn loan_fee(tx: &impl TxMeta, payer: &Pubkey, mint: &Pubkey) -> Option<u128> {
    let owner = |account: u8| {
        tx.token_balances()
            .iter()
            .find(|t| t.account_index == account && t.mint == *mint)
            .map(|t| t.owner)
    };
    // (lent, repaid) by each owner, only if the first move was the loan.
    let mut loans: BTreeMap<Pubkey, Option<(u128, u128)>> = BTreeMap::new();
    for (program, ix) in instructions(tx) {
        if !is_token_program(program) {
            continue;
        }
        let Some((from, to, amount)) = transfer_move(&ix.data, &ix.accounts) else {
            continue;
        };
        let (Some(from), Some(to)) = (owner(from), owner(to)) else {
            continue;
        };
        if from != *payer && to == *payer {
            let loan = loans.entry(from).or_insert(Some((0, 0)));
            if let Some((lent, _)) = loan {
                *lent += u128::from(amount);
            }
        } else if from == *payer && to != *payer {
            let loan = loans.entry(to).or_insert(None);
            if let Some((_, repaid)) = loan {
                *repaid += u128::from(amount);
            }
        }
    }
    let held = |lender: &Pubkey| {
        let of = |side: fn(&TokenBalance) -> u64| -> u128 {
            tx.token_balances()
                .iter()
                .filter(|t| t.owner == *lender && t.mint == *mint)
                .map(|t| u128::from(side(t)))
                .sum()
        };
        of(|t| t.pre).max(of(|t| t.post))
    };
    loans
        .into_iter()
        .filter_map(|(lender, loan)| loan.map(|(lent, repaid)| (lender, lent, repaid)))
        .filter(|(lender, lent, repaid)| {
            *lent > 0
                && repaid >= lent
                && (repaid - lent).saturating_mul(MAX_LOAN_FEE_DENOM) <= *lent
                && held(lender) >= *lent
        })
        .max_by_key(|(_, lent, _)| *lent)
        .map(|(_, lent, repaid)| repaid - lent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::mint::USDC;
    use crate::constants::token_program::SPL_TOKEN;
    use crate::tx::OwnedTx;

    const PAYER: u8 = 0;
    const SYSTEM: u8 = 1;
    const TOKEN: u8 = 2;
    const DEX: u8 = 3;
    const TIP: u8 = 4;
    const WALLET: u8 = 5;
    /// Token accounts: the payer's and the wallet's USDC, a lender's, and the payer's wSOL.
    const PAYER_USDC: u8 = 6;
    const WALLET_USDC: u8 = 7;
    const LENDER_USDC: u8 = 8;
    const PAYER_WSOL: u8 = 9;

    fn key(n: u8) -> Pubkey {
        Pubkey::new_from_array([n + 100; 32])
    }

    fn keys() -> Vec<Pubkey> {
        let mut keys: Vec<Pubkey> = (0..10).map(key).collect();
        keys[usize::from(SYSTEM)] = SYSTEM_PROGRAM;
        keys[usize::from(TOKEN)] = SPL_TOKEN;
        keys[usize::from(DEX)] = PUMPSWAP_AMM;
        // One of Jito's.
        keys[usize::from(TIP)] =
            Pubkey::from_str_const("96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5");
        keys
    }

    fn ix(program: u8, accounts: &[u8], data: &[u8]) -> Instruction {
        Instruction {
            program_id_index: program,
            accounts: accounts.to_vec(),
            data: data.to_vec(),
        }
    }

    fn sol(from: u8, to: u8, lamports: u64) -> Instruction {
        ix(
            SYSTEM,
            &[from, to],
            &[&[2, 0, 0, 0][..], &lamports.to_le_bytes()].concat(),
        )
    }

    fn token(from: u8, to: u8, amount: u64) -> Instruction {
        ix(
            TOKEN,
            &[from, to, PAYER],
            &[&[3][..], &amount.to_le_bytes()].concat(),
        )
    }

    fn balance(
        account_index: u8,
        mint: Pubkey,
        owner: Pubkey,
        pre: u64,
        post: u64,
    ) -> TokenBalance {
        TokenBalance {
            account_index,
            mint,
            owner,
            pre,
            post,
        }
    }

    fn tx(instructions: Vec<Instruction>) -> OwnedTx {
        OwnedTx::new(keys())
            .with_top_level(instructions)
            .with_token_balances(vec![
                balance(PAYER_USDC, USDC, key(PAYER), 0, 0),
                balance(WALLET_USDC, USDC, key(WALLET), 0, 40),
                balance(LENDER_USDC, USDC, key(50), 10_000, 10_000),
            ])
    }

    #[test]
    fn landing_cost_is_the_fee_and_the_payers_own_tips() {
        let tx = tx(vec![
            sol(PAYER, TIP, 1_000),
            sol(PAYER, TIP, 20),
            sol(PAYER, WALLET, 300), // not a tip account
            sol(WALLET, TIP, 4_000), // not the fee payer's money
        ])
        .with_fee(5);
        assert_eq!(landing_cost(&tx, &key(PAYER)), 1_025);
    }

    /// The payer's lamports rise by 2,500. 2,000 is the rent of the wSOL account it closed, which
    /// also held 500 of proceeds.
    #[test]
    fn returned_rent_is_not_a_gain() {
        let mut balances = vec![(0, 0); 10];
        balances[usize::from(PAYER)] = (10_000, 12_500);
        balances[usize::from(PAYER_WSOL)] = (2_000, 0);
        let close = ix(TOKEN, &[PAYER_WSOL, PAYER, PAYER], &[9]);
        let closed = tx(vec![close.clone(), close]).with_account_balances(balances.clone());
        assert_eq!(
            payer_lamports(&closed, &key(PAYER)),
            500,
            "closed once, however often named"
        );

        let to_another = ix(TOKEN, &[PAYER_WSOL, WALLET, PAYER], &[9]);
        let closed = tx(vec![to_another]).with_account_balances(balances);
        assert_eq!(payer_lamports(&closed, &key(PAYER)), 2_500);
    }

    #[test]
    fn a_forward_goes_to_a_wallet_that_only_receives() {
        let sent = |instructions| forward(&tx(instructions), &key(PAYER));
        let wsol = |amount| Some(Forward { mint: WSOL, amount });
        assert_eq!(
            sent(vec![
                sol(PAYER, WALLET, 30),
                sol(PAYER, TIP, 900),
                token(PAYER_USDC, WALLET_USDC, 40)
            ]),
            wsol(30),
            "SOL comes first, and a tip is no forward"
        );
        assert_eq!(
            sent(vec![token(PAYER_USDC, WALLET_USDC, 40)]),
            Some(Forward {
                mint: USDC,
                amount: 40
            })
        );
        assert_eq!(
            sent(vec![ix(DEX, &[WALLET], &[]), sol(PAYER, WALLET, 30)]),
            None,
            "an account of the swap is paid for the swap"
        );
        assert_eq!(
            sent(vec![
                sol(PAYER, PAYER_WSOL, 30),
                ix(TOKEN, &[PAYER_WSOL], &[18])
            ]),
            None,
            "wrapping SOL moves it nowhere"
        );
        assert_eq!(
            sent(vec![
                token(WALLET_USDC, PAYER_USDC, 7),
                token(PAYER_USDC, WALLET_USDC, 40)
            ]),
            None,
            "a wallet that also paid is a counterparty"
        );
    }

    #[test]
    fn a_loan_comes_first_and_costs_at_most_one_percent() {
        let fee = |moves: [(u8, u8, u64); 2]| {
            let moves = moves.map(|(from, to, amount)| token(from, to, amount));
            loan_fee(&tx(moves.to_vec()), &key(PAYER), &USDC)
        };
        assert_eq!(
            fee([
                (LENDER_USDC, PAYER_USDC, 1_000),
                (PAYER_USDC, LENDER_USDC, 1_010)
            ]),
            Some(10)
        );
        assert_eq!(
            fee([
                (LENDER_USDC, PAYER_USDC, 1_000),
                (PAYER_USDC, LENDER_USDC, 1_011)
            ]),
            None
        );
        assert_eq!(
            fee([
                (LENDER_USDC, PAYER_USDC, 1_000),
                (PAYER_USDC, LENDER_USDC, 999)
            ]),
            None
        );
        assert_eq!(
            fee([
                (PAYER_USDC, LENDER_USDC, 1_000),
                (LENDER_USDC, PAYER_USDC, 1_000)
            ]),
            None
        );
        assert_eq!(
            fee([
                (WALLET_USDC, PAYER_USDC, 1_000),
                (PAYER_USDC, WALLET_USDC, 1_000)
            ]),
            None,
            "it never held that much to lend"
        );
    }
}
