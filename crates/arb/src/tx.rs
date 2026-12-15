//! The normalized transaction model and the `TxMeta` trait that decouples the parser from its source.
//!
//! A confirmed Solana transaction arrives in different shapes: a Yellowstone gRPC
//! `SubscribeUpdateTransactionInfo`, an RPC `getTransaction` response, a litesvm
//! `TransactionMetadata`, or a captured fixture. They share the same logical content, so the parser
//! consumes it through [`TxMeta`] and an adapter converts each source into this normalized model.
//! This keeps the parser free of any proto or runtime dependency.
//!
//! The instruction account indices and the program-id index reference the FULL ordered account list:
//! the message's static keys, then the loaded writable addresses, then the loaded readonly addresses
//! (the ALT expansion). The adapter concatenates them so [`TxMeta::account_keys`] returns that full
//! list and the walker resolves an index directly.

use solana_pubkey::Pubkey;

/// A compiled instruction: the program and accounts are stored as indices into the full account list,
/// exactly as the wire format carries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// Index of the program id in the full account list.
    pub program_id_index: u8,
    /// Indices of this instruction's accounts in the full account list, in order.
    pub accounts: Vec<u8>,
    /// The raw instruction data.
    pub data: Vec<u8>,
}

/// An inner (CPI) instruction, tagged with the top-level instruction it executes under and its CPI
/// stack height (1 is a top-level instruction; an inner instruction is 2 or deeper).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InnerInstruction {
    /// The index (into [`TxMeta::top_level_instructions`]) of the top-level instruction this CPI runs
    /// under.
    pub parent_index: u8,
    /// The CPI stack height (>= 2 for a real inner instruction).
    pub stack_height: u8,
    /// The compiled instruction itself.
    pub instruction: Instruction,
}

/// A token account's balance before and after the transaction, as the meta's pre/post token-balance
/// arrays carry it. The adapter matches the source's pre and post entries by `(account_index, mint)`
/// and produces one of these per token account the transaction touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenBalance {
    /// Index of the token account in the full account list.
    pub account_index: u8,
    /// The token mint.
    pub mint: Pubkey,
    /// The token account's owner (the wallet or authority), as the meta reports it.
    pub owner: Pubkey,
    /// The raw token amount before the transaction (atomic units).
    pub pre: u64,
    /// The raw token amount after the transaction (atomic units).
    pub post: u64,
}

impl TokenBalance {
    /// The net change in atomic units (`post - pre`): negative when the account paid out, positive when
    /// it received.
    pub fn delta(&self) -> i128 {
        self.post as i128 - self.pre as i128
    }
}

/// A confirmed transaction's content the parser needs, source-agnostic. Implemented by an in-memory
/// [`OwnedTx`] and by borrowing adapters over a gRPC update or a litesvm metadata.
pub trait TxMeta {
    /// The full ordered account list: static keys, then loaded writable, then loaded readonly. The
    /// program-id and account indices in the instructions reference this list.
    fn account_keys(&self) -> &[Pubkey];

    /// The top-level instructions, in execution order.
    fn top_level_instructions(&self) -> &[Instruction];

    /// The inner (CPI) instructions, each tagged with its parent top-level index and stack height.
    fn inner_instructions(&self) -> &[InnerInstruction];

    /// The pre/post token-account balances the transaction touched, for amount extraction. The default
    /// is empty, for sources that carry no token-balance metadata (or when it is not needed).
    fn token_balances(&self) -> &[TokenBalance] {
        &[]
    }

    /// The number of leading account keys that signed the transaction (the message header's
    /// `numRequiredSignatures`). The first signer is the fee payer. Defaults to 1, the minimum (the fee
    /// payer always signs); a source that carries the real header overrides it.
    fn num_required_signatures(&self) -> u8 {
        1
    }

    /// The fee payer: the first account key, which always signs and pays. `None` only for an empty
    /// account list.
    fn fee_payer(&self) -> Option<&Pubkey> {
        self.account_keys().first()
    }

    /// The signing accounts: the leading [`num_required_signatures`](TxMeta::num_required_signatures)
    /// account keys (clamped to the list length), the fee payer first. These separate a trading wallet
    /// or bot from the pool PDAs it trades against, which never sign, so the swap and arb classifiers use
    /// them to tell a market maker's co-signed fill from a pool's liquidity flow.
    fn signers(&self) -> &[Pubkey] {
        let n = (self.num_required_signatures() as usize).min(self.account_keys().len());
        &self.account_keys()[..n]
    }

    /// The pubkey an index resolves to in the full account list, or `None` if out of range.
    fn key_at(&self, index: u8) -> Option<&Pubkey> {
        self.account_keys().get(index as usize)
    }

    /// Whether the account at `index` was writable in this transaction (the message header's
    /// signer/writable split, extended by the ALT `writableIndexes`/`readonlyIndexes`). `Some(true)` or
    /// `Some(false)` when the source resolved the split; `None` when the source does not carry it (or
    /// the index is out of range). A pool-state derivation that needs writability (a shared readonly
    /// authority is never a pool's own state account) must treat `None` as "unknown", not "not
    /// writable". The default is `None`, so a source without the split skips the writability check
    /// and never marks every account readonly.
    fn is_writable(&self, _index: u8) -> Option<bool> {
        None
    }

    /// The transaction's program log lines, in order. Some venues (Meteora DAMM v1, pump.fun) `emit!`
    /// their fill amounts to a `Program data:` log line rather than moving the traded tokens as plain
    /// SPL transfers, so an event decoder reads them here. Defaults to empty for a source that carries no
    /// logs (or does not need them); a gRPC/fixture adapter over a confirmed tx populates them.
    fn log_messages(&self) -> &[String] {
        &[]
    }

    /// Whether the transaction FAILED (reverted). A reverted tx still lists the instructions it
    /// attempted and may carry partial event/transfer bytes in its meta, so instruction/event-based
    /// detectors gate on this to avoid a false positive. Defaults to `false` (landed).
    fn failed(&self) -> bool {
        false
    }

    /// The native-SOL (lamport) pre/post balance of each account, indexed to match
    /// [`account_keys`](TxMeta::account_keys) (entry `i` is `(pre, post)` for `account_keys[i]`). Used to
    /// spot a forwarded-profit wallet (a native-SOL gain at a non-vault account) that never shows in the
    /// token balances. Defaults to empty for a source that carries no lamport balances.
    fn account_balances(&self) -> &[(u64, u64)] {
        &[]
    }

    /// The network fee in lamports (base and priority) the fee payer was charged. It has to come with
    /// [`account_balances`](TxMeta::account_balances): the balances are net of it, and the profit is
    /// reported before costs. Defaults to 0, for a source that carries no lamport balances.
    fn fee(&self) -> u64 {
        0
    }
}

/// An owned, in-memory [`TxMeta`]: the normalized model any source converts into. Build it with
/// [`OwnedTx::new`] and the `with_*` setters, or construct the fields directly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnedTx {
    pub account_keys: Vec<Pubkey>,
    /// The number of leading `account_keys` that signed the transaction (the fee payer is the first).
    pub num_required_signatures: u8,
    pub top_level: Vec<Instruction>,
    pub inner: Vec<InnerInstruction>,
    pub token_balances: Vec<TokenBalance>,
    /// The transaction's program log lines (for the event-based venue decoders). Empty when unused.
    pub log_messages: Vec<String>,
    /// Whether the transaction reverted. `false` (landed) unless set.
    pub failed: bool,
    /// Native-SOL (lamport) pre/post balance per account, indexed to `account_keys`.
    pub account_balances: Vec<(u64, u64)>,
    /// The network fee in lamports.
    pub fee: u64,
    /// Per-account writability, indexed to `account_keys`. Empty means unknown (the default,
    /// [`is_writable`](TxMeta::is_writable) returns `None` for every index); a source that resolved the
    /// header/ALT split populates one entry per `account_keys` slot via
    /// [`with_writable`](OwnedTx::with_writable).
    pub writable: Vec<bool>,
}

impl OwnedTx {
    /// An empty transaction with the given full account list, the fee payer (`account_keys[0]`) the lone
    /// signer until [`with_signers`](OwnedTx::with_signers) records the real count.
    pub fn new(account_keys: Vec<Pubkey>) -> Self {
        Self {
            account_keys,
            num_required_signatures: 1,
            top_level: Vec::new(),
            inner: Vec::new(),
            token_balances: Vec::new(),
            log_messages: Vec::new(),
            failed: false,
            account_balances: Vec::new(),
            fee: 0,
            writable: Vec::new(),
        }
    }

    /// Set the number of leading account keys that signed (the message header's `numRequiredSignatures`).
    pub fn with_signers(mut self, num_required_signatures: u8) -> Self {
        self.num_required_signatures = num_required_signatures;
        self
    }

    /// Set the top-level instructions.
    pub fn with_top_level(mut self, top_level: Vec<Instruction>) -> Self {
        self.top_level = top_level;
        self
    }

    /// Set the inner (CPI) instructions.
    pub fn with_inner(mut self, inner: Vec<InnerInstruction>) -> Self {
        self.inner = inner;
        self
    }

    /// Set the pre/post token balances.
    pub fn with_token_balances(mut self, token_balances: Vec<TokenBalance>) -> Self {
        self.token_balances = token_balances;
        self
    }

    /// Set the program log lines (for the event-based venue decoders).
    pub fn with_log_messages(mut self, log_messages: Vec<String>) -> Self {
        self.log_messages = log_messages;
        self
    }

    /// Mark the transaction as reverted.
    pub fn with_failed(mut self, failed: bool) -> Self {
        self.failed = failed;
        self
    }

    /// Set the native-SOL pre/post balances (indexed to `account_keys`).
    pub fn with_account_balances(mut self, account_balances: Vec<(u64, u64)>) -> Self {
        self.account_balances = account_balances;
        self
    }

    /// Set the network fee in lamports.
    pub fn with_fee(mut self, fee: u64) -> Self {
        self.fee = fee;
        self
    }

    /// Set per-account writability (indexed to `account_keys`; one entry per key resolves
    /// [`is_writable`](TxMeta::is_writable) for that index).
    pub fn with_writable(mut self, writable: Vec<bool>) -> Self {
        self.writable = writable;
        self
    }
}

impl TxMeta for OwnedTx {
    fn account_keys(&self) -> &[Pubkey] {
        &self.account_keys
    }

    fn num_required_signatures(&self) -> u8 {
        self.num_required_signatures
    }

    fn top_level_instructions(&self) -> &[Instruction] {
        &self.top_level
    }

    fn inner_instructions(&self) -> &[InnerInstruction] {
        &self.inner
    }

    fn token_balances(&self) -> &[TokenBalance] {
        &self.token_balances
    }

    fn log_messages(&self) -> &[String] {
        &self.log_messages
    }

    fn failed(&self) -> bool {
        self.failed
    }

    fn account_balances(&self) -> &[(u64, u64)] {
        &self.account_balances
    }

    fn fee(&self) -> u64 {
        self.fee
    }

    fn is_writable(&self, index: u8) -> Option<bool> {
        if self.writable.is_empty() {
            None
        } else {
            self.writable.get(index as usize).copied()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_at_resolves_and_bounds_check() {
        let a = Pubkey::new_unique();
        let b = Pubkey::new_unique();
        let tx = OwnedTx::new(vec![a, b]);
        assert_eq!(tx.key_at(0), Some(&a));
        assert_eq!(tx.key_at(1), Some(&b));
        assert_eq!(
            tx.key_at(2),
            None,
            "out-of-range index is None, not a panic"
        );
    }

    #[test]
    fn fee_payer_and_signers_from_the_header() {
        let keys: Vec<Pubkey> = (0..4).map(|_| Pubkey::new_unique()).collect();
        // Two signers: the fee payer and one co-signer.
        let tx = OwnedTx::new(keys.clone()).with_signers(2);
        assert_eq!(tx.fee_payer(), Some(&keys[0]), "fee payer is the first key");
        assert_eq!(tx.signers(), &keys[..2], "the leading two keys signed");

        // The default new() makes the fee payer the lone signer.
        let solo = OwnedTx::new(keys.clone());
        assert_eq!(solo.signers(), &keys[..1]);

        // A signer count past the account list is clamped, never a panic; an empty tx has no fee payer.
        assert_eq!(
            OwnedTx::new(keys.clone()).with_signers(9).signers(),
            &keys[..]
        );
        assert_eq!(OwnedTx::new(vec![]).fee_payer(), None);
        assert!(OwnedTx::new(vec![]).signers().is_empty());
    }

    #[test]
    fn is_writable_resolves_in_range_and_is_none_when_unknown() {
        let keys: Vec<Pubkey> = (0..3).map(|_| Pubkey::new_unique()).collect();
        let known = OwnedTx::new(keys.clone()).with_writable(vec![true, false, true]);
        assert_eq!(known.is_writable(0), Some(true));
        assert_eq!(known.is_writable(1), Some(false));
        assert_eq!(
            known.is_writable(3),
            None,
            "out-of-range index is None, not a panic"
        );

        // An empty writable vector (the default) means the source never resolved the split.
        let unknown = OwnedTx::new(keys);
        assert_eq!(unknown.is_writable(0), None);
    }
}
