//! SPL token instruction helpers for the swap-leg decoder.
//!
//! Just the two primitives a swap/transfer walk needs: recognizing a token program and pulling the
//! `(source, destination, amount)` out of a `Transfer` / `TransferChecked`. Both operate on raw
//! instruction bytes + the instruction's account-index list, so they are source-agnostic.

use solana_pubkey::Pubkey;

/// SPL Token `Transfer` instruction discriminant (the first data byte).
const TRANSFER: u8 = 3;
/// SPL Token `TransferChecked` instruction discriminant.
const TRANSFER_CHECKED: u8 = 12;
/// SPL Token `CloseAccount`: one byte, no arguments.
const CLOSE_ACCOUNT: [u8; 1] = [9];
/// SPL Token `InitializeAccount`, `InitializeAccount2` and `InitializeAccount3` discriminants.
const INITIALIZE_ACCOUNT: [u8; 3] = [1, 16, 18];

/// Decode an SPL `Transfer` / `TransferChecked` into `(source account index, destination account
/// index, amount)`. Returns `None` for any non-transfer token instruction (mint, burn, close, ...) or
/// malformed data.
///
/// KNOWN GAP: the Token-2022 transfer-fee `TransferCheckedWithFee` (the outer `TransferFeeExtension`
/// discriminant 26, sub-instruction 1, with the amount at a DIFFERENT offset - data[2..10], not
/// data[1..9]) is NOT decoded here and returns None. It is rare for swaps: a fee-bearing mint is almost
/// always moved with a plain `TransferChecked` (12) and the token program withholds the fee
/// automatically, so the swap leg still decodes (gross amount; the held fee is within the
/// amount-vs-delta scan's tolerance). Add it (and the `26` arm, amount at data[2..10]) only against a
/// REAL fixture that exercises it - the offset must be verified on-chain, not from the spec alone.
pub fn transfer_move(data: &[u8], accounts: &[u8]) -> Option<(u8, u8, u64)> {
    let dst = match *data.first()? {
        TRANSFER => *accounts.get(1)?,
        TRANSFER_CHECKED => *accounts.get(2)?,
        _ => return None,
    };
    let amount = u64::from_le_bytes(data.get(1..9)?.try_into().ok()?);
    Some((*accounts.first()?, dst, amount))
}

/// The `(account, destination of its lamports)` of a `CloseAccount`.
pub fn close_account(data: &[u8], accounts: &[u8]) -> Option<(u8, u8)> {
    (data == CLOSE_ACCOUNT).then_some(())?;
    Some((*accounts.first()?, *accounts.get(1)?))
}

/// The token account an `InitializeAccount` opens.
pub fn opened_account(data: &[u8], accounts: &[u8]) -> Option<u8> {
    data.first()
        .filter(|tag| INITIALIZE_ACCOUNT.contains(tag))?;
    accounts.first().copied()
}

/// True when `program` is one of the SPL token programs (Tokenkeg / Token-2022).
pub fn is_token_program(program: &Pubkey) -> bool {
    program == &crate::constants::token_program::SPL_TOKEN
        || program == &crate::constants::token_program::SPL_TOKEN_2022
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_move_reads_source_dest_amount() {
        // Transfer (disc 3): accounts = [source, dest, authority]; amount at data[1..9].
        let mut data = vec![TRANSFER];
        data.extend_from_slice(&1234u64.to_le_bytes());
        assert_eq!(transfer_move(&data, &[7, 9, 3]), Some((7, 9, 1234)));

        // TransferChecked (disc 12): accounts = [source, mint, dest, authority]; dest is index 2.
        let mut checked = vec![TRANSFER_CHECKED];
        checked.extend_from_slice(&555u64.to_le_bytes());
        assert_eq!(transfer_move(&checked, &[7, 8, 9, 3]), Some((7, 9, 555)));

        // A non-transfer instruction (e.g. burn) and truncated data both decline, never panic.
        assert_eq!(transfer_move(&[8, 0, 0], &[7, 9]), None);
        assert_eq!(transfer_move(&[TRANSFER, 1, 2], &[7, 9]), None);
        assert_eq!(transfer_move(&data, &[7]), None); // too few accounts
    }

    #[test]
    fn opening_and_closing_an_account() {
        assert_eq!(close_account(&[9], &[4, 0, 0]), Some((4, 0)));
        assert_eq!(close_account(&[9, 1], &[4, 0, 0]), None);
        assert_eq!(close_account(&[9], &[4]), None);
        assert_eq!(opened_account(&[18, 7, 7], &[4, 1]), Some(4));
        assert_eq!(opened_account(&[9], &[4, 1]), None);
        assert_eq!(opened_account(&[], &[4]), None);
    }

    #[test]
    fn is_token_program_matches_both_token_programs() {
        assert!(is_token_program(
            &crate::constants::token_program::SPL_TOKEN
        ));
        assert!(is_token_program(
            &crate::constants::token_program::SPL_TOKEN_2022
        ));
        assert!(!is_token_program(&Pubkey::default()));
    }
}
