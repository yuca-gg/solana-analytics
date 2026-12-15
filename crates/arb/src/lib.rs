//! Solana arbitrage and wash-trading detection from confirmed transactions.
//!
//! Everything works on [`tx::TxMeta`], a source-agnostic view of a confirmed transaction: an adapter
//! converts its source (a gRPC update, an RPC `getTransaction` response, a captured fixture) into the
//! normalized instruction model, and the same code then reads all of them.
//!
//! [`detect()`] is the whole of it: the swap legs of a transaction, and its arbitrage with the
//! profit, or its wash trade. The parts it is made of are public too:
//!
//! - [`decode::decode_swap_legs`] decodes each swap instruction into a [`swap_leg::SwapLeg`]: the
//!   pool it traded against and the actual in/out amounts, read from the inner SPL-token transfers.
//!   Venues are recognized through the [`dex`] registry.
//! - [`arb::detect_arb`] reads the fee payer's token-balance deltas ([`arb::owner_mint_deltas`]) and
//!   the decoded legs, and reports an atomic arbitrage cycle and its profit.
//! - [`swap_leg::detect_wash`] flags a same-pool round trip: volume made on one pool, never an
//!   arbitrage.

pub mod arb;
pub mod constants;
pub mod decode;
pub mod detect;
pub mod dex;
mod logs;
pub mod programs;
mod sol;
pub mod spl;
pub mod swap_leg;
mod tip_accounts;
pub mod tx;

pub use detect::{Arb, Detection, Kind, detect};
pub use swap_leg::{SwapLeg, WashSignal, detect_wash};
pub use tx::{InnerInstruction, Instruction, OwnedTx, TokenBalance, TxMeta};
