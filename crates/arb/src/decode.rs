//! The DEX-agnostic swap-leg decoder: one [`SwapLeg`] per swap instruction, with the pool it traded
//! against and the ACTUAL in/out amounts read from the inner SPL-token transfers.
//!
//! Source-agnostic: it walks a [`TxMeta`] (top-level + inner instructions, token balances, logs), so a
//! gRPC update, an RPC response, and a captured fixture all decode through the same code. A swap's
//! inner transfers move tokens between the swapper's own accounts and the pool's vault accounts;
//! the accounts NOT owned by the fee payer are the pool side, and their set identifies the pool.
//! Amounts are the largest transfer into / out of a vault. Two venues report their fill via a
//! `Program data:` log instead of a transfer (Meteora DAMM v1's vault-nested swap, pump.fun's
//! native-SOL trade); those are read from the logs.

use std::collections::{HashMap, HashSet};

use crate::constants::discriminators::liquidity;
use crate::constants::mint::{WSOL, is_base_mint};
use crate::constants::program::{
    BYREAL_CLMM, DERIVERSE, METEORA_DAMM_V1, METEORA_DLMM, ORCA_WHIRLPOOL, PANCAKE_CLMM, PUMP_FUN,
    RAYDIUM_CLMM,
};
use crate::dex::{dex_label, match_swap, pool_state_position};
use crate::programs::is_aggregator;
use solana_pubkey::Pubkey;

use crate::logs::{InvokeStack, program_data};
use crate::spl::{is_token_program, transfer_move};
use crate::swap_leg::SwapLeg;
use crate::tx::{InnerInstruction, Instruction, TxMeta};

/// The nearest aggregator/router ANCESTOR of the inner instruction at `idx` within `group`, found by
/// walking the CPI parent chain via `stack_height` (a parent is the nearest preceding instruction one
/// level shallower), finally falling back to the top-level program `top`. None when no router executed
/// this leg. This is what lets an arb that chains two routers attribute each hop to the right one.
fn enclosing_aggregator(
    group: &[&InnerInstruction],
    idx: usize,
    top: Option<Pubkey>,
    full: &[Pubkey],
) -> Option<Pubkey> {
    // inner instructions are stack_height >= 2; height 1 is the (out-of-group) top-level instruction.
    let mut height = group.get(idx).map(|i| i.stack_height).unwrap_or(2);
    let mut i = idx;
    let top_agg = || top.filter(is_aggregator);
    let prog = |k: usize| {
        full.get(group[k].instruction.program_id_index as usize)
            .copied()
    };
    while height > 1 {
        if height - 1 == 1 {
            return top_agg(); // parent is the top-level instruction
        }
        // the CPI parent: nearest preceding inner instruction exactly one level shallower.
        let parent = (0..i).rev().find(|&k| group[k].stack_height == height - 1);
        match parent {
            Some(k) => {
                if let Some(p) = prog(k).filter(is_aggregator) {
                    return Some(p);
                }
                i = k;
                height -= 1;
            }
            None => return top_agg(), // chain broke (malformed heights); fall back to the top-level
        }
    }
    top_agg()
}

/// What a single non-fee-payer owner holds among one swap's token transfers.
#[derive(Default)]
struct OwnerHold {
    accounts: Vec<u8>,
    /// Distinct mints this owner's vaults hold in the swap. An AMM pool authority holds 2+ (its reserve
    /// pair); a fee recipient or a routing account holds just one. Tracked separately from base/token so
    /// base<->base pools (wSOL/USDC, USDC/USDT) are still recognized.
    mints: Vec<Pubkey>,
    base_mint: Option<Pubkey>,
    token_mint: Option<Pubkey>,
}

/// One swap instruction's decoded pool + the actual in/out the swapper traded.
#[derive(Default)]
struct PoolDecode {
    pool: Vec<Pubkey>,
    /// The pool's on-chain STATE account, derived by [`derive_pool_state`]. `None` until that runs (or
    /// when it finds no candidate).
    pool_state: Option<Pubkey>,
    token: Option<Pubkey>,
    base: Option<Pubkey>,
    mint_in: Option<Pubkey>,
    mint_out: Option<Pubkey>,
    amount_in: u64,
    amount_out: u64,
    dex_fee: u64,
    dex_fee_mint: Option<Pubkey>,
}

impl PoolDecode {
    /// Whether the traded pair is decoded: both mints known and distinct. Each amount-extraction
    /// stage runs only while this is false.
    fn pair_resolved(&self) -> bool {
        self.mint_in.is_some() && self.mint_out.is_some() && self.mint_in != self.mint_out
    }
}

/// The per-transaction context every pool decode reads: the full account list, the fee payer that
/// separates the swapper's token accounts from the pool's, and the token-balance indices (owner /
/// mint / largest held balance per account index).
struct DecodeCtx<'a> {
    full: &'a [Pubkey],
    fee_payer: &'a Pubkey,
    /// The transaction's signing accounts. A pool vault authority is a program PDA and can never
    /// sign, so a signer-owned token account is a trader's, not a pool's.
    signers: Vec<Pubkey>,
    /// Owners whose token accounts move under MORE THAN ONE venue instruction in this tx: the
    /// cycle's through-party (a router settlement PDA, a bot's non-signing trading wallet), never a
    /// pool - a pool's vaults move only under its own venue's instruction. Populated by
    /// [`through_owners`] before leg decode; pool candidacy prefers leg-local owners and falls back
    /// to these only when no leg-local owner exists (a same-pool wash round trip: the pool owner
    /// legitimately spans both legs and must still resolve). Without this, a router PDA in a routed
    /// two-venue cycle (holding both mints, reserves covering the amounts, never signing) is absorbed
    /// as a second pool candidate, making largest-in equal largest-out and zeroing the pair.
    through_owners: HashSet<Pubkey>,
    /// The through-owners that trade on more than one venue. No pool does that, but a venue with one
    /// vault authority for all its pools (Meteora DAMM v2) is itself a through-owner when a route
    /// crosses two of them, and only this tells it from the trader.
    multi_venue_owners: HashSet<Pubkey>,
    owner_of: HashMap<u32, Pubkey>,
    mint_of: HashMap<u32, Pubkey>,
    reserve_of: HashMap<u32, u128>,
    /// Per-`full`-index writability, from [`TxMeta::is_writable`]. Empty (or all `None`) when the
    /// source never resolved the header/ALT split; [`derive_pool_state`] treats that as "unknown" and
    /// never activates, rather than misreading it as "every account is readonly".
    writable: Vec<Option<bool>>,
    /// Pubkeys that ARE a token account in this tx (the accounts carrying a pre/post token balance).
    /// A pool-state candidate that is itself a token account is a vault, never the venue's state
    /// account.
    token_accounts: HashSet<Pubkey>,
    /// Every program id this tx invokes (top-level and inner, at any depth). A pool-state candidate
    /// picked by the structural rule cannot be a program id.
    program_ids: HashSet<Pubkey>,
    /// Every mint this tx's token balances reference (the `mint_of` values): a currency mint moved by
    /// ANY leg, plus a pool's own LP mint when its fee account earns a balance (minted trading fees
    /// land in a token account of the LP mint, so the LP mint enters `mint_of` the same way a currency
    /// mint does). A pool-state candidate cannot be a mint: a currency mint is shared identity across
    /// every pool that trades it (the same collapsed-arc failure writability kills for Raydium AMM v4's
    /// global authority), and a plain mint account never carries a token balance, so it slips past
    /// [`token_accounts`](Self::token_accounts) - the classic SPL Token-Swap family (Orca v1/v2, Aldrin,
    /// Dooar, Saros, Fluxbeam, DexLab, Stabble) keeps its pool state and authority READONLY on a swap,
    /// so rule 2 is the only rule that reaches them, and this set is what rules a mint out.
    mints: HashSet<Pubkey>,
}

impl<'a> DecodeCtx<'a> {
    fn new(tx: &impl TxMeta, full: &'a [Pubkey], fee_payer: &'a Pubkey) -> Self {
        let signers = tx.signers().to_vec();
        let mut owner_of: HashMap<u32, Pubkey> = HashMap::new();
        let mut mint_of: HashMap<u32, Pubkey> = HashMap::new();
        let mut reserve_of: HashMap<u32, u128> = HashMap::new();
        for tb in tx.token_balances() {
            let idx = u32::from(tb.account_index);
            owner_of.entry(idx).or_insert(tb.owner);
            mint_of.entry(idx).or_insert(tb.mint);
            let e = reserve_of.entry(idx).or_default();
            *e = (*e).max(tb.pre as u128).max(tb.post as u128);
        }
        let token_accounts: HashSet<Pubkey> = mint_of
            .keys()
            .filter_map(|&idx| full.get(idx as usize).copied())
            .collect();
        let mints: HashSet<Pubkey> = mint_of.values().copied().collect();
        let writable: Vec<Option<bool>> =
            (0..full.len()).map(|i| tx.is_writable(i as u8)).collect();
        let mut program_ids: HashSet<Pubkey> = HashSet::new();
        for ix in tx.top_level_instructions() {
            if let Some(p) = full.get(ix.program_id_index as usize) {
                program_ids.insert(*p);
            }
        }
        for iix in tx.inner_instructions() {
            if let Some(p) = full.get(iix.instruction.program_id_index as usize) {
                program_ids.insert(*p);
            }
        }
        Self {
            full,
            fee_payer,
            signers,
            through_owners: HashSet::new(),
            multi_venue_owners: HashSet::new(),
            owner_of,
            mint_of,
            reserve_of,
            writable,
            token_accounts,
            program_ids,
            mints,
        }
    }

    fn owner(&self, idx: u8) -> Option<Pubkey> {
        self.owner_of.get(&u32::from(idx)).copied()
    }

    fn mint(&self, idx: u8) -> Option<Pubkey> {
        self.mint_of.get(&u32::from(idx)).copied()
    }

    /// The largest balance the token account at `idx` HELD across the tx (its reserve), if known.
    fn reserve(&self, idx: u8) -> Option<u128> {
        self.reserve_of.get(&u32::from(idx)).copied()
    }

    /// Whether `full[idx]` was writable in this tx, or `None` when out of range or unknown.
    fn is_writable(&self, idx: u8) -> Option<bool> {
        self.writable.get(idx as usize).copied().flatten()
    }

    fn fee_payer_owns(&self, idx: u8) -> bool {
        self.owner(idx) == Some(*self.fee_payer)
    }
}

/// The SPL transfers of one swap's instruction group, split by the swap's own account set: `internal`
/// moves both of whose accounts the swap named (the vault flow), `boundary` moves crossing into or out
/// of that set. `by_owner` aggregates what each non-fee-payer owner held across the internal moves.
#[derive(Default)]
struct TransferScan {
    swap_set: HashSet<u8>,
    internal: Vec<(u8, u8, u64)>,
    boundary: Vec<(u8, u8, u64)>,
    by_owner: HashMap<Pubkey, OwnerHold>,
}

/// The contiguous CPI subtree of the instruction at `group[pos]`: every following instruction with a
/// greater `stack_height`, up to (not including) the next instruction at `pos`'s height or shallower.
fn cpi_subtree<'a>(group: &'a [&'a InnerInstruction], pos: usize) -> &'a [&'a InnerInstruction] {
    let height = group.get(pos).map(|i| i.stack_height).unwrap_or(2);
    let mut end = pos + 1;
    while end < group.len() && group[end].stack_height > height {
        end += 1;
    }
    &group[(pos + 1).min(group.len())..end]
}

/// Decode a swap leg's pool + amounts from the inner transfers. `leg_pos` is the swap instruction's
/// index within `group` for a ROUTER-NESTED leg (isolate its own CPI subtree first), or None for a
/// TOP-LEVEL leg (whose `group` is already only its own inner instructions).
fn decode_pool(
    ctx: &DecodeCtx,
    program: &Pubkey,
    swap_accounts: &[u8],
    group: &[&InnerInstruction],
    leg_pos: Option<usize>,
) -> PoolDecode {
    if let Some(pos) = leg_pos {
        let subtree = cpi_subtree(group, pos);
        if !subtree.is_empty() {
            let d = decode_pool_scan(ctx, program, swap_accounts, subtree);
            // pump.fun moves SOL without a token transfer, so half a pair is normal there and its
            // event has the other half. The group would fill it with the amounts of another hop.
            if d.pair_resolved() || *program == PUMP_FUN {
                return d;
            }
        }
    }
    decode_pool_scan(ctx, program, swap_accounts, group)
}

/// Collect the group's SPL transfers relative to the swap's account set, aggregating per-owner
/// holdings for the internal (vault-side) moves. A vault whose reserve never covered the moved amount
/// is skipped (a pass-through, not a pool reserve).
fn scan_transfers(
    ctx: &DecodeCtx,
    swap_accounts: &[u8],
    group: &[&InnerInstruction],
) -> TransferScan {
    let mut scan = TransferScan {
        swap_set: swap_accounts.iter().copied().collect(),
        ..TransferScan::default()
    };
    for iix in group {
        let Some(p) = ctx.full.get(iix.instruction.program_id_index as usize) else {
            continue;
        };
        if !is_token_program(p) {
            continue;
        }
        let Some((src, dst, amount)) =
            transfer_move(&iix.instruction.data, &iix.instruction.accounts)
        else {
            continue;
        };
        let (src_in, dst_in) = (scan.swap_set.contains(&src), scan.swap_set.contains(&dst));
        if src_in != dst_in {
            scan.boundary.push((src, dst, amount));
            continue;
        }
        if !(src_in && dst_in) {
            continue;
        }
        scan.internal.push((src, dst, amount));
        for idx in [src, dst] {
            let Some(owner) = ctx.owner(idx) else {
                continue;
            };
            if owner == *ctx.fee_payer {
                continue;
            }
            if ctx.reserve(idx).is_some_and(|r| r < amount as u128) {
                continue;
            }
            let hold = scan.by_owner.entry(owner).or_default();
            if !hold.accounts.contains(&idx) {
                hold.accounts.push(idx);
            }
            if let Some(mint) = ctx.mint(idx) {
                if !hold.mints.contains(&mint) {
                    hold.mints.push(mint);
                }
                if is_base_mint(&mint) {
                    hold.base_mint.get_or_insert(mint);
                } else {
                    hold.token_mint.get_or_insert(mint);
                }
            }
        }
    }
    scan
}

/// Identify the pool: the accounts of every owner holding 2+ distinct mints (an AMM authority's
/// reserve pair). When no owner qualifies, fall back to EVERY non-fee-payer owner's accounts (a
/// single-vault venue). Fills `d.pool`/`token`/`base` and returns the authority account set, plus,
/// for each ABSORBED owner, how many distinct mints it held - [`derive_pool_state`]'s rule 1 needs
/// this to tell a real AMM authority (2+ mints, or the leg's only absorbed owner) from a vault-nested
/// intermediary that owns just one side of the reserve (Meteora DAMM v1's `a_vault`/`b_vault` PDAs).
fn pool_from_holdings(
    d: &mut PoolDecode,
    ctx: &DecodeCtx,
    scan: &TransferScan,
) -> (HashSet<u8>, HashMap<Pubkey, usize>) {
    let mut authority: HashSet<u8> = HashSet::new();
    let mut owner_mints: HashMap<Pubkey, usize> = HashMap::new();
    let mut absorb =
        |d: &mut PoolDecode, authority: &mut HashSet<u8>, owner: &Pubkey, hold: &OwnerHold| {
            for idx in &hold.accounts {
                authority.insert(*idx);
                if let Some(acct) = ctx.full.get(*idx as usize).copied() {
                    d.pool.push(acct);
                }
            }
            d.token = d.token.or(hold.token_mint);
            d.base = d.base.or(hold.base_mint);
            owner_mints.insert(*owner, hold.mints.len());
        };
    // A self-owned vault (a token account that is its own authority) can only be a program's
    // reserve, never a trader's or a router's account, so it outranks every holding-shape rule
    // below. Venues that keep one such vault per asset (Deriverse, Manifest, ZeroFi, AlphaQ) have no
    // 2-mint owner of their own; without this the 2-mint owner elected is the trader side (a router
    // PDA that pays in and collects on every hop, or a smart wallet holding both mints), which
    // reverses the leg.
    for (owner, hold) in &scan.by_owner {
        let self_owned = hold
            .accounts
            .iter()
            .any(|&i| ctx.full.get(i as usize) == Some(owner));
        if self_owned && !ctx.through_owners.contains(owner) {
            absorb(d, &mut authority, owner, hold);
        }
    }
    if authority.is_empty() {
        for (owner, hold) in &scan.by_owner {
            if hold.mints.len() >= 2 && !ctx.through_owners.contains(owner) {
                absorb(d, &mut authority, owner, hold);
            }
        }
    }
    if authority.is_empty() {
        for (owner, hold) in &scan.by_owner {
            if hold.mints.len() >= 2 && !ctx.multi_venue_owners.contains(owner) {
                absorb(d, &mut authority, owner, hold);
            }
        }
    }
    if authority.is_empty() {
        for (owner, hold) in &scan.by_owner {
            if hold.mints.len() >= 2 {
                absorb(d, &mut authority, owner, hold);
            }
        }
    }
    if authority.is_empty() {
        for (owner, hold) in &scan.by_owner {
            absorb(d, &mut authority, owner, hold);
        }
    }
    d.pool.sort_unstable();
    d.pool.dedup();
    (authority, owner_mints)
}

/// The pool's on-chain STATE account (the account owned by the venue's program, what a block explorer
/// shows as "the pool"), derived from the vaults [`pool_from_holdings`] absorbed into `d.pool` plus
/// each account's on-chain writability. Three rules, in order, first match wins:
///
/// 0. **Registry-pinned position.** [`crate::dex::pool_state_position`] names a fixed
///    position in `swap_accounts` for venues whose ABI defeats rule 1 AND rule 2 structurally: Scorch
///    interleaves THREE same-program config accounts (base asset, USDC asset, market) right next to
///    each other, all writable, all sub-pool-owned, all equally plausible - the vault authority
///    (position 0) is a single PDA shared by every market and READONLY on a swap, so rule 1 abstains,
///    and rule 2's first-writable-non-token walk lands on the base or USDC AssetConfig (position 13)
///    instead of the MarketConfig (position 15), which is the pool. Nothing in the transaction's own
///    structure tells the three apart; only the documented ABI does, so the registry pins it. This
///    rule does NOT require writability (unlike 1 and 2): ABI knowledge does not need the structural
///    filter that stands in for it when nothing else is known, and it runs even when the source never
///    resolved the header/ALT split. A LIGHT sanity check still applies before electing: the pinned
///    index must be in range of `swap_accounts`, the resolved account must not itself be a token
///    account, and it must not be the fee payer - a mismatched account count already returns `None`
///    from the registry (the pin is guarded by the exact ABI length it was proven against), so these
///    catch a corrupted/unexpected shape rather than the common case. Sanity failure or no registry
///    entry falls through to rule 1.
/// 1. **Vault owner.** Walk `d.pool`'s vaults (sorted, so the result is deterministic). A vault's
///    owner is elected when it (a) is not itself a token account, (b) holds 2+ distinct mints among
///    the leg's absorbed accounts OR is the leg's ONLY absorbed owner, (c) appears among the venue
///    instruction's own accounts (`swap_accounts`), and (d) is writable there. Covers a venue whose
///    vault authority IS the state account (Whirlpool, Raydium CLMM, Meteora DLMM, PumpSwap, pump.fun's
///    bonding curve). The writability check is what keeps this from picking Raydium AMM v4's global,
///    shared, READONLY vault authority - without it, every v4 pool would collapse onto one identity.
///    The mint-count check is what keeps this from picking one of Meteora DAMM v1's `a_vault`/`b_vault`
///    PDAs: its liquidity sits behind a SEPARATE Vault program, so the swap absorbs two intermediary
///    owners, each holding just ONE side of the reserve (one mint) - neither looks like an AMM
///    authority, so rule 1 elects nobody and rule 2 resolves the real pool. pump.fun's bonding curve
///    also owns a single-mint vault (the SOL side is native, never absorbed), but it is the leg's ONLY
///    absorbed owner, so condition (b)'s second clause still elects it.
/// 2. **Structural.** The first account of `swap_accounts`, in instruction order, that is writable, is
///    not a signer, holds no token balance in this tx, is not a referenced program id, is not the fee
///    payer, is not a [`DecodeCtx::through_owners`] through-party, and is not one of [`DecodeCtx::mints`]
///    (a mint). Covers a self-owned-vault venue (Manifest, Raydium AMM v4's own `amm`, Phoenix's
///    market) and a vault-nested venue (Meteora DAMM v1's pool account). The through-owner exclusion
///    matters when rule 1 abstains for a GOOD reason (a venue like Aquifer legitimately has two
///    single-mint per-asset authorities, so neither looks like an AMM authority) and the venue
///    instruction ALSO names the cycle's router settlement PDA (through_owners) as an early writable
///    account: without the exclusion, a multi-hop router wrap (a router's settlement
///    account, present because the router pre-funds/collects the leg) wins structurally over the real
///    per-asset authority sitting later in the account list. The mint exclusion matters for the classic
///    SPL Token-Swap family (Orca v1/v2, Aldrin, Dooar, Saros, Fluxbeam, DexLab, Stabble): its pool
///    state and vault authority are both READONLY on a swap, so rule 1 never gets a writable candidate
///    and rule 2 is the only rule that ever reaches the leg - and the classic ABI passes the pool's LP
///    mint (and sometimes a currency mint) directly among the swap's own accounts. A mint never carries
///    a token balance of its own, so it is not a `token_accounts` member either, and a currency/LP mint
///    is shared identity across every pool that trades it - the same collapsed-arc failure writability
///    rules out for Raydium AMM v4's global authority. With both rule 1's candidates and the mint ruled
///    out, this family resolves `pool_state = None` and the caller falls back to the first vault: the
///    honest result for a venue this decoder cannot resolve a state account for.
///
/// `d.pool_state` stays `None` when rule 0 does not apply and the source never reports writability
/// (rules 1 and 2 need it and only activate once it is known, so a source that has not been taught the
/// header/ALT split collapses to the first vault for every venue rule 0 does not cover)
/// or when no rule elects a candidate.
///
/// A vault's authority can also be a transfer's `authority` that has nothing to do with the pool (a
/// router PDA signing on the trader's behalf) - rule 1 never looks at a transfer's
/// authority field, only at the ABSORBED VAULTS' owners, so it cannot pick up a through-party.
///
/// KNOWN LIMITATION: a relayed single-hop swap (no second venue scope anywhere in the tx, so
/// `through_owners` is empty) can still name the relayer's own settlement PDA as an early writable,
/// non-token account - structurally identical to a legitimate self-owned-vault venue's state account,
/// with nothing in the transaction to tell them apart. Fixing this needs a signal beyond what a
/// single transaction's own structure carries.
fn derive_pool_state(
    d: &mut PoolDecode,
    ctx: &DecodeCtx,
    program: &Pubkey,
    swap_accounts: &[u8],
    authority: &HashSet<u8>,
    owner_mints: &HashMap<Pubkey, usize>,
) {
    if let Some(pos) = pool_state_position(program, swap_accounts.len())
        && let Some(&idx) = swap_accounts.get(pos)
        && let Some(key) = ctx.full.get(idx as usize).copied()
        && !ctx.token_accounts.contains(&key)
        && key != *ctx.fee_payer
    {
        d.pool_state = Some(key);
        return;
    }
    if ctx.writable.iter().all(Option::is_none) {
        return;
    }
    for vault in &d.pool {
        let Some(&vault_idx) = authority
            .iter()
            .find(|&&i| ctx.full.get(i as usize) == Some(vault))
        else {
            continue;
        };
        let Some(owner) = ctx.owner(vault_idx) else {
            continue;
        };
        if ctx.token_accounts.contains(&owner) {
            continue;
        }
        let mints_here = owner_mints.get(&owner).copied().unwrap_or(0);
        if mints_here < 2 && owner_mints.len() != 1 {
            continue;
        }
        let Some(&owner_idx) = swap_accounts
            .iter()
            .find(|&&i| ctx.full.get(i as usize) == Some(&owner))
        else {
            continue;
        };
        if ctx.is_writable(owner_idx) == Some(true) {
            d.pool_state = Some(owner);
            return;
        }
    }
    for &idx in swap_accounts {
        if ctx.is_writable(idx) != Some(true) {
            continue;
        }
        let Some(key) = ctx.full.get(idx as usize).copied() else {
            continue;
        };
        if ctx.signers.contains(&key) || key == *ctx.fee_payer {
            continue;
        }
        if ctx.token_accounts.contains(&key) || ctx.program_ids.contains(&key) {
            continue;
        }
        if ctx.through_owners.contains(&key) || ctx.mints.contains(&key) {
            continue;
        }
        d.pool_state = Some(key);
        return;
    }
}

/// Amounts from the vault flow, reported from the TRADER's side of the trade.
///
/// The election: the largest internal transfer INTO an authority account elects `mint_in` (and,
/// when its source is not itself a vault, the PAYER - that source's owner); the largest transfer OUT elects `mint_out` and the RECEIVER. The
/// AMOUNTS then come from the elected trader's NET flow over the leg's scope, not from the
/// single largest transfer:
///
/// - `amount_in` = everything the payer sent of `mint_in` (the vault pay-in PLUS what the venue
///   routed from the payer to third parties: a protocol fee, a coin creator vault - the entry
///   fee is a DECOMPOSITION of the pay-in, see [`third_party_fee`]), MINUS what the pool
///   returned to the payer in the same mint (an exact-out swap's unspent-input refund). A
///   PumpSwap `BuyExactQuoteIn` that pays 4_077_181 into the vault and 36_622 to three fee
///   accounts cost the trader 4_113_803, which the venue's own BuyEvent agrees with. A Meteora
///   DLMM `SwapExactOut2` that takes 96_353_610 and hands 65_879 back cost 96_287_731, the
///   vault's net gain.
/// - `amount_out` = everything the pool paid the receiver of `mint_out`, summed (a payout split
///   across several transfers to one recipient is one fill),
///   minus anything the receiver sent back to the pool in that mint. What the pool pays OTHER
///   parties on the way out (a sell-side protocol fee, a cashback dock) never reached the
///   trader and stays out, so a sell's `amount_out` is unchanged by the trader view.
///
/// When a side's trader has no resolvable owner, or the side's largest transfer is a
/// vault-to-vault move, that side keeps the elected maximum (the pre-trader-view behavior).
fn amounts_from_vault_flow(
    d: &mut PoolDecode,
    ctx: &DecodeCtx,
    scan: &TransferScan,
    authority: &HashSet<u8>,
) {
    let mut payer: Option<Pubkey> = None;
    let mut receiver: Option<Pubkey> = None;
    for (src, dst, amount) in &scan.internal {
        if authority.contains(dst) && *amount > d.amount_in {
            d.amount_in = *amount;
            d.mint_in = ctx.mint(*dst);
            payer = if authority.contains(src) {
                None
            } else {
                ctx.owner(*src)
            };
        }
        if authority.contains(src) && *amount > d.amount_out {
            d.amount_out = *amount;
            d.mint_out = ctx.mint(*src);
            receiver = if authority.contains(dst) {
                None
            } else {
                ctx.owner(*dst)
            };
        }
    }
    // A transfer's mint, from whichever endpoint carries a token balance.
    let mint_of = |src: u8, dst: u8| ctx.mint(src).or_else(|| ctx.mint(dst));
    if let (Some(mint_in), Some(payer)) = (d.mint_in, payer) {
        let (mut paid, mut returned) = (0u128, 0u128);
        for (src, dst, amount) in &scan.internal {
            if mint_of(*src, *dst) != Some(mint_in) {
                continue;
            }
            if ctx.owner(*src) == Some(payer) && ctx.owner(*dst) != Some(payer) {
                paid = paid.saturating_add(u128::from(*amount));
            } else if authority.contains(src) && ctx.owner(*dst) == Some(payer) {
                returned = returned.saturating_add(u128::from(*amount));
            }
        }
        if paid > 0 {
            d.amount_in = u64::try_from(paid.saturating_sub(returned)).unwrap_or(u64::MAX);
        }
    }
    if let (Some(mint_out), Some(receiver)) = (d.mint_out, receiver) {
        let (mut received, mut sent_back) = (0u128, 0u128);
        for (src, dst, amount) in &scan.internal {
            if mint_of(*src, *dst) != Some(mint_out) {
                continue;
            }
            if authority.contains(src) && ctx.owner(*dst) == Some(receiver) {
                received = received.saturating_add(u128::from(*amount));
            } else if ctx.owner(*src) == Some(receiver) && authority.contains(dst) {
                sent_back = sent_back.saturating_add(u128::from(*amount));
            }
        }
        if received > 0 {
            d.amount_out = u64::try_from(received.saturating_sub(sent_back)).unwrap_or(u64::MAX);
        }
    }
}

/// Fallback: amounts from the boundary transfers (a venue that settles outside its own account set,
/// so the vault flow never showed a distinct pair). Applied only when it yields a distinct pair.
fn amounts_from_boundary(d: &mut PoolDecode, ctx: &DecodeCtx, scan: &TransferScan) {
    let (mut in_amt, mut out_amt) = (0u64, 0u64);
    let (mut in_mint, mut out_mint): (Option<Pubkey>, Option<Pubkey>) = (None, None);
    for (src, dst, amount) in &scan.boundary {
        if scan.swap_set.contains(dst) && !scan.swap_set.contains(src) && *amount > in_amt {
            in_amt = *amount;
            in_mint = ctx.mint(*dst);
        }
        if scan.swap_set.contains(src) && !scan.swap_set.contains(dst) && *amount > out_amt {
            out_amt = *amount;
            out_mint = ctx.mint(*src);
        }
    }
    if in_mint.is_some() && out_mint.is_some() && in_mint != out_mint {
        d.amount_in = in_amt;
        d.mint_in = in_mint;
        d.amount_out = out_amt;
        d.mint_out = out_mint;
    }
}

/// Last fallback: the fee payer's own net per-mint delta over ALL of the group's transfers. The
/// largest pay-out is the input, the largest gain the output. Applied only for a distinct pair.
fn amounts_from_fee_payer_delta(d: &mut PoolDecode, ctx: &DecodeCtx, scan: &TransferScan) {
    let mut delta: HashMap<Pubkey, i128> = HashMap::new();
    for (src, dst, amount) in scan.internal.iter().chain(scan.boundary.iter()) {
        if ctx.fee_payer_owns(*src)
            && let Some(m) = ctx.mint(*src)
        {
            *delta.entry(m).or_default() -= *amount as i128;
        }
        if ctx.fee_payer_owns(*dst)
            && let Some(m) = ctx.mint(*dst)
        {
            *delta.entry(m).or_default() += *amount as i128;
        }
    }
    let paid = delta
        .iter()
        .filter(|(_, v)| **v < 0)
        .max_by_key(|(_, v)| -**v);
    let recv = delta
        .iter()
        .filter(|(_, v)| **v > 0)
        .max_by_key(|(_, v)| **v);
    if let (Some((&im, iv)), Some((&om, ov))) = (paid, recv)
        && im != om
    {
        d.mint_in = Some(im);
        d.amount_in = (-*iv) as u64;
        d.mint_out = Some(om);
        d.amount_out = *ov as u64;
    }
}

/// The venue's explicit protocol fee: internal transfers from the swap side (an authority account or
/// the fee payer) to a THIRD party, summed per mint; the largest mint total wins. A transfer at least
/// as large as the leg's main amount for that mint is the trade itself, not a fee.
fn third_party_fee(
    d: &mut PoolDecode,
    ctx: &DecodeCtx,
    scan: &TransferScan,
    authority: &HashSet<u8>,
) {
    let mut fee_by_mint: HashMap<Pubkey, u64> = HashMap::new();
    for (src, dst, amount) in &scan.internal {
        let from_swap = authority.contains(src) || ctx.fee_payer_owns(*src);
        let to_third_party = !authority.contains(dst) && !ctx.fee_payer_owns(*dst);
        let Some(m) = ctx.mint(*dst) else {
            continue;
        };
        let main_for_mint = if Some(m) == d.mint_in {
            d.amount_in
        } else if Some(m) == d.mint_out {
            d.amount_out
        } else {
            0
        };
        if from_swap && to_third_party && *amount < main_for_mint {
            *fee_by_mint.entry(m).or_default() += *amount;
        }
    }
    if let Some((mint, total)) = fee_by_mint.into_iter().max_by_key(|(_, v)| *v) {
        d.dex_fee = total;
        d.dex_fee_mint = Some(mint);
    }
}

/// One full pool decode over `group`: identify the pool from the per-owner holdings, then extract the
/// traded pair through the three amount stages (vault flow, boundary, fee-payer delta), each running
/// only while the pair is unresolved. An unresolved decode zeroes the pair (a venue-only leg).
fn decode_pool_scan(
    ctx: &DecodeCtx,
    program: &Pubkey,
    swap_accounts: &[u8],
    group: &[&InnerInstruction],
) -> PoolDecode {
    let scan = scan_transfers(ctx, swap_accounts, group);
    let mut d = PoolDecode::default();
    let (authority, owner_mints) = pool_from_holdings(&mut d, ctx, &scan);
    derive_pool_state(
        &mut d,
        ctx,
        program,
        swap_accounts,
        &authority,
        &owner_mints,
    );
    amounts_from_vault_flow(&mut d, ctx, &scan, &authority);
    if !d.pair_resolved() {
        amounts_from_boundary(&mut d, ctx, &scan);
    }
    if !d.pair_resolved() {
        amounts_from_fee_payer_delta(&mut d, ctx, &scan);
    }
    if !d.pair_resolved() {
        d.mint_in = None;
        d.mint_out = None;
        d.amount_in = 0;
        d.amount_out = 0;
    }
    if d.mint_in.is_some() && d.mint_out.is_some() {
        third_party_fee(&mut d, ctx, &scan, &authority);
    }
    d
}

/// Meteora DAMM v1's traded in/out amounts, in swap order, decoded from its Anchor `Swap` events (its
/// SPL transfers carry vault LP-share amounts, not the real fill).
fn meteora_swap_events(logs: &[String]) -> Vec<(u64, u64)> {
    const SWAP_EVENT_DISC: [u8; 8] = [0x51, 0x6c, 0xe3, 0xbe, 0xcd, 0xd0, 0x0a, 0xc4];
    let mut out = Vec::new();
    for line in logs {
        let Some(bytes) = program_data(line) else {
            continue;
        };
        if bytes.len() >= 24 && bytes[..8] == SWAP_EVENT_DISC {
            // The length check makes each fixed-width slice conversion infallible.
            let in_amount = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            let out_amount = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
            out.push((in_amount, out_amount));
        }
    }
    out
}

/// A decoded pump.fun `TradeEvent`: which token, the SOL + token amounts moved, and the direction.
struct PumpFunTrade {
    mint: Pubkey,
    sol_amount: u64,
    token_amount: u64,
    /// true = buy (SOL in, token out); false = sell.
    is_buy: bool,
}

/// pump.fun `TradeEvent`s in this tx (a pump.fun swap against NATIVE SOL leaves the SOL side as a
/// plain lamport move transfer-decode cannot price). The event is attributed to the pump.fun program
/// via the invoke/success log frames, because its 8-byte discriminator collides with other programs'
/// same-named `TradeEvent`.
fn pumpfun_trade_events(logs: &[String]) -> Vec<PumpFunTrade> {
    const TRADE_EVENT_DISC: [u8; 8] = [0xbd, 0xdb, 0x7f, 0xd3, 0x4e, 0xe6, 0x61, 0xee];
    let pumpfun = PUMP_FUN.to_string();
    let mut out = Vec::new();
    let mut stack = InvokeStack::default();
    for line in logs {
        let Some(b) = program_data(line) else {
            stack.observe(line);
            continue;
        };
        if stack.top() == Some(pumpfun.as_str()) && b.len() >= 57 && b[..8] == TRADE_EVENT_DISC {
            // The length check makes each fixed-width slice conversion infallible.
            let mint = Pubkey::new_from_array(b[8..40].try_into().unwrap());
            let sol_amount = u64::from_le_bytes(b[40..48].try_into().unwrap());
            let token_amount = u64::from_le_bytes(b[48..56].try_into().unwrap());
            out.push(PumpFunTrade {
                mint,
                sol_amount,
                token_amount,
                is_buy: b[56] != 0,
            });
        }
    }
    out
}

/// Fill each venue-only pump.fun leg (mints unresolved) from the program's `TradeEvent`. Legs and
/// events are both in execution order, so each leg takes the first event of its token that is left:
/// a buy and a sell on one curve get their own amounts.
pub fn fill_pumpfun_from_events(legs: &mut [SwapLeg], logs: &[String]) {
    let mut events = pumpfun_trade_events(logs);
    for leg in legs.iter_mut().filter(|leg| leg.program == PUMP_FUN) {
        let of_token = leg
            .token
            .and_then(|t| events.iter().position(|e| e.mint == t));
        let Some(event) = of_token.or((events.len() == 1).then_some(0)) else {
            continue;
        };
        let PumpFunTrade {
            mint: ev_mint,
            sol_amount: sol,
            token_amount: tok,
            is_buy,
        } = events.remove(event);
        if leg.mint_in.is_some() || leg.mint_out.is_some() {
            continue;
        }
        let token_mint = leg.token.unwrap_or(ev_mint);
        let (mi, mo, ai, ao) = if is_buy {
            (WSOL, token_mint, sol, tok)
        } else {
            (token_mint, WSOL, tok, sol)
        };
        leg.mint_in = Some(mi);
        leg.mint_out = Some(mo);
        leg.amount_in = ai;
        leg.amount_out = ao;
    }
}

/// Owners whose token accounts move under more than one venue instruction: the cycle's
/// through-party (see [`DecodeCtx::through_owners`]). Mirrors the leg-emission walk: one scope per
/// would-be leg (a top-level venue's whole group, an inner venue's CPI subtree), counting each
/// non-fee-payer, non-signer transfer-endpoint owner once per scope. The second set holds those
/// seen under more than one venue program.
fn through_owners(
    ctx: &DecodeCtx,
    tx: &impl TxMeta,
    inner_by_top: &HashMap<u8, Vec<&InnerInstruction>>,
) -> (HashSet<Pubkey>, HashSet<Pubkey>) {
    let full = tx.account_keys();
    // The venue program of each scope an owner moved in.
    let mut venues_by_owner: HashMap<Pubkey, Vec<Pubkey>> = HashMap::new();
    let mut count_scope = |venue: Pubkey, group: &[&InnerInstruction]| {
        let mut seen: HashSet<Pubkey> = HashSet::new();
        for iix in group {
            let Some(p) = full.get(iix.instruction.program_id_index as usize) else {
                continue;
            };
            if !is_token_program(p) {
                continue;
            }
            let Some((src, dst, _)) =
                transfer_move(&iix.instruction.data, &iix.instruction.accounts)
            else {
                continue;
            };
            for idx in [src, dst] {
                let Some(owner) = ctx.owner(idx) else {
                    continue;
                };
                if owner == *ctx.fee_payer || ctx.signers.contains(&owner) {
                    continue;
                }
                seen.insert(owner);
            }
        }
        for owner in seen {
            venues_by_owner.entry(owner).or_default().push(venue);
        }
    };
    let venue = |ix: &Instruction| {
        full.get(ix.program_id_index as usize)
            .copied()
            .filter(|p| match_swap(p, &ix.data).is_some() || dex_label(p).is_some())
    };
    let empty: Vec<&InnerInstruction> = Vec::new();
    for (top_idx, ix) in tx.top_level_instructions().iter().enumerate() {
        let group = inner_by_top
            .get(&(top_idx as u8))
            .unwrap_or(&empty)
            .as_slice();
        let top_venue = venue(ix);
        if let Some(p) = top_venue {
            count_scope(p, group);
        }
        // A venue that calls another settles its own swap there, so its pool moves in both scopes.
        // Both count as the outer venue.
        let mut outer = top_venue.map(|p| (group.len(), p));
        for (j, iix) in group.iter().enumerate() {
            if let Some(p) = venue(&iix.instruction) {
                let subtree = cpi_subtree(group, j);
                outer = outer.filter(|(end, _)| j < *end);
                let (_, counted_as) = *outer.get_or_insert((j + 1 + subtree.len(), p));
                count_scope(counted_as, subtree);
            }
        }
    }
    venues_by_owner.retain(|_, venues| venues.len() >= 2);
    let multi_venue = venues_by_owner
        .iter()
        .filter(|(_, venues)| venues.iter().any(|venue| *venue != venues[0]))
        .map(|(owner, _)| *owner)
        .collect();
    (venues_by_owner.into_keys().collect(), multi_venue)
}

/// A pool MAINTENANCE instruction on a recognized venue: add/remove liquidity, open/close a
/// position, claim its fees. Never a swap - but the evidence-required `dex_label` path would
/// still emit a leg for one whenever the transfer evidence resolves a pair, and an LP rebalance
/// resolves one by construction (the remove hands both reserves to the trader, the re-add sends
/// both back, and the group-level scan reads a "pair" out of pure liquidity churn; two such
/// instructions then decode identically and collapse into one leg scaled x2 that matches no
/// transfer on the wire). Keyed on
/// the DISCRIMINATOR, never the venue, so the same programs' real swaps are untouched. Only the
/// venues with an observed phantom (the Raydium CLMM family, Meteora DLMM) plus Whirlpool
/// (whose maintenance sighashes the CLMM family shares) are gated.
///
/// Deriverse is gated on everything but its one swap, the length-qualified `Swap` the registry
/// matches: everything else on the program (deposits, margin and perp actions, its
/// Kamino repay-and-withdraw wrapper) moves money through the same self-owned vaults; its tag-85
/// repay-and-withdraw would otherwise read as a USDT -> USDC "swap".
pub fn is_pool_maintenance(program: &Pubkey, data: &[u8]) -> bool {
    if *program == DERIVERSE {
        return match_swap(program, data).is_none();
    }
    let Some(d) = data.get(..8) else {
        return false;
    };
    if *program == RAYDIUM_CLMM || *program == PANCAKE_CLMM || *program == BYREAL_CLMM {
        liquidity::raydium_clmm::ALL.iter().any(|x| x == d)
    } else if *program == METEORA_DLMM {
        liquidity::meteora_dlmm::ALL.iter().any(|x| x == d)
            || liquidity::meteora_dlmm_fees::ALL.iter().any(|x| x == d)
    } else if *program == ORCA_WHIRLPOOL {
        liquidity::orca_whirlpool::ALL.iter().any(|x| x == d)
    } else {
        false
    }
}

/// An instruction that adds or removes pool liquidity or claims its fees. What it pays the fee
/// payer is its own money.
pub fn is_position_change(program: &Pubkey, data: &[u8]) -> bool {
    *program != DERIVERSE && is_pool_maintenance(program, data)
}

/// Inner instructions grouped by their parent top-level index, in order.
fn inner_by_top(tx: &impl TxMeta) -> HashMap<u8, Vec<&InnerInstruction>> {
    let mut groups: HashMap<u8, Vec<&InnerInstruction>> = HashMap::new();
    for iix in tx.inner_instructions() {
        groups.entry(iix.parent_index).or_default().push(iix);
    }
    groups
}

/// The owners that traded on more than one venue here, other than the signers: a router, or the
/// wallet a program trades for. See [`DecodeCtx::multi_venue_owners`].
pub(crate) fn multi_venue_owners(tx: &impl TxMeta, fee_payer: &Pubkey) -> HashSet<Pubkey> {
    let ctx = DecodeCtx::new(tx, tx.account_keys(), fee_payer);
    through_owners(&ctx, tx, &inner_by_top(tx)).1
}

/// Decode one [`SwapLeg`] per swap INSTRUCTION (top-level and router-inner), each with the pool it
/// traded against and the pool's mints. `fee_payer` separates the swapper's own token accounts from the
/// pool's.
pub fn decode_swap_legs(tx: &impl TxMeta, fee_payer: &Pubkey) -> Vec<SwapLeg> {
    let full = tx.account_keys();
    let mut ctx = DecodeCtx::new(tx, full, fee_payer);
    let inner_by_top = inner_by_top(tx);
    (ctx.through_owners, ctx.multi_venue_owners) = through_owners(&ctx, tx, &inner_by_top);

    let meteora_events = meteora_swap_events(tx.log_messages());
    let mut meteora_event_idx = 0usize;

    let mut legs = Vec::new();
    let empty: Vec<&InnerInstruction> = Vec::new();
    let mut push_leg = |program: Pubkey,
                        label: &'static str,
                        accounts: &[u8],
                        group: &[&InnerInstruction],
                        leg_pos: Option<usize>,
                        require_evidence: bool,
                        aggregator: Option<Pubkey>| {
        let mut d = decode_pool(&ctx, &program, accounts, group, leg_pos);
        // Meteora DAMM v1 reports the real fill in its Swap event (the transfers move LP shares);
        // events appear in instruction order, so pair them positionally with the venue's legs.
        if !require_evidence
            && program == METEORA_DAMM_V1
            && let Some(&(in_amount, out_amount)) = meteora_events.get(meteora_event_idx)
        {
            meteora_event_idx += 1;
            let mint_at = |pos: usize| accounts.get(pos).and_then(|a| ctx.mint(*a));
            if let (Some(mi), Some(mo)) = (mint_at(1), mint_at(2))
                && mi != mo
            {
                d.mint_in = Some(mi);
                d.mint_out = Some(mo);
                d.amount_in = in_amount;
                d.amount_out = out_amount;
            }
        }
        if require_evidence && (d.pool.is_empty() || d.mint_in.is_none()) {
            return;
        }
        legs.push(SwapLeg {
            program,
            label,
            pool: d.pool,
            pool_state: d.pool_state,
            token: d.token,
            base: d.base,
            mint_in: d.mint_in,
            mint_out: d.mint_out,
            amount_in: d.amount_in,
            amount_out: d.amount_out,
            aggregator,
            dex_fee: if aggregator.is_some() { 0 } else { d.dex_fee },
            dex_fee_mint: if aggregator.is_some() {
                None
            } else {
                d.dex_fee_mint
            },
        });
    };
    for (top_idx, ix) in tx.top_level_instructions().iter().enumerate() {
        let group = inner_by_top
            .get(&(top_idx as u8))
            .unwrap_or(&empty)
            .as_slice();
        let p_top = full.get(ix.program_id_index as usize).copied();
        if let Some(p) = p_top {
            let nested_venue_swaps = group
                .iter()
                .filter(|iix| {
                    full.get(iix.instruction.program_id_index as usize)
                        .is_some_and(|q| *q != p && match_swap(q, &iix.instruction.data).is_some())
                })
                .count();
            if nested_venue_swaps >= 2 {
                // a multi-hop router/executor wrapper: emit no leg of its own.
            } else if let Some(label) = match_swap(&p, &ix.data) {
                push_leg(p, label, &ix.accounts, group, None, false, None);
            } else if let Some(label) = dex_label(&p)
                && !is_pool_maintenance(&p, &ix.data)
            {
                push_leg(p, label, &ix.accounts, group, None, true, None);
            }
        }
        for (j, iix) in group.iter().enumerate() {
            if let Some(p) = full.get(iix.instruction.program_id_index as usize).copied() {
                let agg = enclosing_aggregator(group, j, p_top, full);
                if let Some(label) = match_swap(&p, &iix.instruction.data) {
                    push_leg(
                        p,
                        label,
                        &iix.instruction.accounts,
                        group,
                        Some(j),
                        false,
                        agg,
                    );
                } else if let Some(label) = dex_label(&p)
                    && !is_pool_maintenance(&p, &iix.instruction.data)
                {
                    push_leg(
                        p,
                        label,
                        &iix.instruction.accounts,
                        group,
                        Some(j),
                        true,
                        agg,
                    );
                }
            }
        }
    }
    if legs.len() > 1 {
        fill_pumpfun_from_events(&mut legs, tx.log_messages());
    }
    // Drop a phantom venue-only leg that just re-reports a token another leg already decoded.
    let decoded_tokens: HashSet<Pubkey> = legs
        .iter()
        .filter(|l| l.mint_in.is_some() && l.mint_out.is_some())
        .filter_map(|l| l.token)
        .collect();
    legs.retain(|l| {
        let venue_only = l.mint_in.is_none() || l.mint_out.is_none();
        let single_account_pool = l.pool.len() == 1;
        let token_already_decoded = l.token.is_some_and(|t| decoded_tokens.contains(&t));
        !(venue_only && single_account_pool && token_already_decoded)
    });
    // Drop phantom venue-only legs from EXECUTOR/wrapper programs (undecoded over a decoded leg's pool).
    let decoded_accts: HashSet<Pubkey> = legs
        .iter()
        .filter(|l| l.mint_in.is_some() && l.mint_out.is_some())
        .flat_map(|l| l.pool.iter().copied())
        .collect();
    legs.retain(|l| {
        let undecoded = l.mint_in.is_none() || l.mint_out.is_none();
        !(undecoded && !l.pool.is_empty() && l.pool.iter().all(|a| decoded_accts.contains(a)))
    });
    collapse_duplicate_fills(legs)
}

/// Collapse EXACT-duplicate legs (identical mints AND amounts): a wrapper re-reporting a nested venue
/// (keep the last, scale 1) vs an N-fill same-program split (sum the N).
fn collapse_duplicate_fills(legs: Vec<SwapLeg>) -> Vec<SwapLeg> {
    type FillKey = (Option<Pubkey>, Option<Pubkey>, u64, u64);
    let mut groups: HashMap<FillKey, Vec<usize>> = HashMap::new();
    for (i, l) in legs.iter().enumerate() {
        if l.mint_in.is_some() && l.mint_out.is_some() && l.amount_in > 0 {
            groups
                .entry((l.mint_in, l.mint_out, l.amount_in, l.amount_out))
                .or_default()
                .push(i);
        }
    }
    let mut drop_leg = vec![false; legs.len()];
    let mut scale: Vec<u64> = vec![1; legs.len()];
    for idxs in groups.values() {
        let Some(&keep) = idxs.last() else {
            continue;
        };
        if idxs.len() < 2 {
            continue;
        }
        let venue = legs[keep].program;
        let fills = idxs.iter().filter(|&&i| legs[i].program == venue).count() as u64;
        for &i in idxs {
            if i != keep {
                drop_leg[i] = true;
            }
        }
        scale[keep] = fills;
    }
    legs.into_iter()
        .zip(drop_leg)
        .zip(scale)
        .filter_map(|((mut leg, drop), scale)| {
            if drop {
                return None;
            }
            if scale > 1 {
                leg.amount_in = leg.amount_in.saturating_mul(scale);
                leg.amount_out = leg.amount_out.saturating_mul(scale);
            }
            Some(leg)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{
        mint::{USDC, WSOL},
        program, token_program,
    };
    use crate::tx::{InnerInstruction, Instruction, OwnedTx, TokenBalance};

    fn pk(n: u8) -> Pubkey {
        Pubkey::new_from_array([n; 32])
    }

    /// An SPL `Transfer` inner instruction (disc 3): accounts `[source, dest, authority]`, amount LE.
    fn transfer_ix(src: u8, dst: u8, amount: u64, parent_index: u8) -> InnerInstruction {
        let mut data = vec![3u8];
        data.extend_from_slice(&amount.to_le_bytes());
        InnerInstruction {
            parent_index,
            stack_height: 2,
            instruction: Instruction {
                program_id_index: 1, // token program
                accounts: vec![src, dst, 0],
                data,
            },
        }
    }

    fn tb(account_index: u8, mint: Pubkey, owner: Pubkey, reserve: u64) -> TokenBalance {
        TokenBalance {
            account_index,
            mint,
            owner,
            pre: reserve,
            post: reserve,
        }
    }

    /// A bare inner instruction at `program_id_index` and CPI depth `stack_height`, for the aggregator
    /// traversal test (accounts/data unused there).
    fn agg_ix(program_id_index: u8, stack_height: u8) -> InnerInstruction {
        InnerInstruction {
            parent_index: 0,
            stack_height,
            instruction: Instruction {
                program_id_index,
                accounts: vec![],
                data: vec![],
            },
        }
    }

    /// `enclosing_aggregator` attributes each swap leg to its NEAREST router ancestor in the CPI tree,
    /// so an arb chaining two routers labels each hop with the router that executed it.
    #[test]
    fn enclosing_aggregator_attributes_each_leg_to_its_nearest_router() {
        let jup = program::JUPITER_V6;
        let dflow = program::DFLOW;
        let dex = program::ORCA_WHIRLPOOL; // a venue, NOT an aggregator
        let full = [jup, dflow, dex];

        // A height-2 leg's only ancestor is the top-level: attribute to it iff it's a router.
        let direct = agg_ix(2, 2);
        let direct = [&direct];
        assert_eq!(
            enclosing_aggregator(&direct, 0, Some(jup), &full),
            Some(jup)
        );
        assert_eq!(enclosing_aggregator(&direct, 0, Some(dex), &full), None);
        assert_eq!(enclosing_aggregator(&direct, 0, None, &full), None);

        // Nested router: [jupiter (h2), leg (h3)] -> the leg's CPI parent is the inner Jupiter.
        let (n0, n1) = (agg_ix(0, 2), agg_ix(2, 3));
        let nested = [&n0, &n1];
        assert_eq!(enclosing_aggregator(&nested, 1, None, &full), Some(jup));

        // Two routers chained [jupiter (h2), dflow (h3), leg (h4)]: the NEAREST (DFlow) wins.
        let (c0, c1, c2) = (agg_ix(0, 2), agg_ix(1, 3), agg_ix(2, 4));
        let chained = [&c0, &c1, &c2];
        assert_eq!(enclosing_aggregator(&chained, 2, None, &full), Some(dflow));

        // Malformed heights (a lone height-3 leg) fall back to the top-level.
        let broken = agg_ix(2, 3);
        let broken = [&broken];
        assert_eq!(
            enclosing_aggregator(&broken, 0, Some(jup), &full),
            Some(jup)
        );
        assert_eq!(enclosing_aggregator(&broken, 0, Some(dex), &full), None);
    }

    #[test]
    fn decodes_a_direct_raydium_swap_pool_and_amounts() {
        // keys: 0 fee_payer, 1 token-prog, 2 raydium, 3 pool base vault, 4 pool token vault,
        // 5 swapper base acct, 6 swapper token acct.
        let fee_payer = pk(100);
        let pool = pk(200);
        let token = pk(9);
        let keys = vec![
            fee_payer,
            token_program::SPL_TOKEN,
            program::RAYDIUM_AMM_V4,
            pk(3),
            pk(4),
            pk(5),
            pk(6),
        ];
        // top-level raydium swap (disc 9) over the vaults + swapper accounts.
        let top = vec![Instruction {
            program_id_index: 2,
            accounts: vec![3, 4, 5, 6],
            data: vec![9],
        }];
        // its inner transfers: swapper base -> pool base vault (in), pool token vault -> swapper token (out).
        let inner = vec![transfer_ix(5, 3, 1000, 0), transfer_ix(4, 6, 5, 0)];
        let balances = vec![
            tb(3, WSOL, pool, 1_000_000),      // pool base vault
            tb(4, token, pool, 1_000_000),     // pool token vault
            tb(5, WSOL, fee_payer, 1_000_000), // swapper base
            tb(6, token, fee_payer, 0),        // swapper token
        ];
        let tx = OwnedTx::new(keys.clone())
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances);

        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1, "one raydium swap leg");
        let l = &legs[0];
        assert_eq!(l.program, program::RAYDIUM_AMM_V4);
        assert_eq!(l.mint_in, Some(WSOL), "swapper paid wSOL into the pool");
        assert_eq!(l.mint_out, Some(token), "and received the token out");
        assert_eq!((l.amount_in, l.amount_out), (1000, 5));
        assert_eq!(l.pool, vec![pk(3), pk(4)], "the two pool vaults, sorted");
        assert_eq!(l.base, Some(WSOL));
        assert_eq!(l.token, Some(token));
        // No .with_writable(...) on this transaction: writability is unknown, so pool_state
        // derivation never activates.
        assert_eq!(l.pool_state, None);
    }

    /// The event decoders read raw offsets out of attacker-controlled log lines; sweep truncated,
    /// oversized, and bit-flipped payloads (seeded xorshift, deterministic) and assert they never
    /// panic and never fabricate an event without the exact discriminator.
    #[test]
    fn fuzz_event_decoders_never_panic_on_garbage_logs() {
        use base64::Engine;
        let mut seed: u64 = 0x9E3779B97F4A7C15;
        let mut rng = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let pumpfun = PUMP_FUN.to_string();
        for len in 0usize..=80 {
            let bytes: Vec<u8> = (0..len).map(|_| (rng() & 0xFF) as u8).collect();
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let logs = vec![
                format!("Program {pumpfun} invoke [1]"),
                format!("Program data: {b64}"),
                "Program data: %%%not-base64%%%".to_string(),
                format!("Program {pumpfun} success"),
            ];
            let _ = meteora_swap_events(&logs);
            let events = pumpfun_trade_events(&logs);
            // A random payload matches the 8-byte discriminator with probability ~2^-64: never here.
            assert!(
                events.is_empty(),
                "garbage bytes must not decode to a trade"
            );
        }
    }

    /// A well-formed pump.fun TradeEvent decodes, but ONLY when the invoke stack attributes the
    /// `Program data:` line to the pump.fun program (the discriminator collides across programs).
    #[test]
    fn pumpfun_trade_event_requires_the_emitting_program_frame() {
        use base64::Engine;
        let mint = pk(7);
        let mut ev = vec![0xbd, 0xdb, 0x7f, 0xd3, 0x4e, 0xe6, 0x61, 0xee];
        ev.extend_from_slice(mint.as_ref());
        ev.extend_from_slice(&500u64.to_le_bytes()); // sol
        ev.extend_from_slice(&123u64.to_le_bytes()); // token
        ev.push(1); // buy
        let b64 = base64::engine::general_purpose::STANDARD.encode(&ev);
        let pumpfun = PUMP_FUN.to_string();

        let attributed = vec![
            format!("Program {pumpfun} invoke [1]"),
            format!("Program data: {b64}"),
            format!("Program {pumpfun} success"),
        ];
        let events = pumpfun_trade_events(&attributed);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].mint, mint);
        assert_eq!((events[0].sol_amount, events[0].token_amount), (500, 123));
        assert!(events[0].is_buy);

        // The same event under ANOTHER program's frame is a colliding discriminator, not a trade.
        let other = vec![
            "Program SomeOtherProgram1111111111111111111111111 invoke [1]".to_string(),
            format!("Program data: {b64}"),
            "Program SomeOtherProgram1111111111111111111111111 success".to_string(),
        ];
        assert!(pumpfun_trade_events(&other).is_empty());
    }

    /// A buy and a sell on one curve: each leg takes the event at its own place.
    #[test]
    fn pumpfun_legs_take_their_events_in_order() {
        use base64::Engine;
        let mint = pk(7);
        let event = |sol: u64, token: u64, buy: u8| {
            let mut ev = vec![0xbd, 0xdb, 0x7f, 0xd3, 0x4e, 0xe6, 0x61, 0xee];
            ev.extend_from_slice(mint.as_ref());
            ev.extend_from_slice(&sol.to_le_bytes());
            ev.extend_from_slice(&token.to_le_bytes());
            ev.push(buy);
            let b64 = base64::engine::general_purpose::STANDARD.encode(&ev);
            format!("Program data: {b64}")
        };
        let logs = [
            format!("Program {PUMP_FUN} invoke [1]"),
            event(500, 123, 1),
            event(490, 123, 0),
        ];
        let leg = SwapLeg {
            program: PUMP_FUN,
            label: "pumpfun",
            pool: vec![pk(1)],
            pool_state: None,
            token: Some(mint),
            base: None,
            mint_in: None,
            mint_out: None,
            amount_in: 0,
            amount_out: 0,
            aggregator: None,
            dex_fee: 0,
            dex_fee_mint: None,
        };
        let mut legs = [leg.clone(), leg];
        fill_pumpfun_from_events(&mut legs, &logs);
        let traded = |l: &SwapLeg| (l.mint_in, l.amount_in, l.mint_out, l.amount_out);
        assert_eq!(traded(&legs[0]), (Some(WSOL), 500, Some(mint), 123));
        assert_eq!(traded(&legs[1]), (Some(mint), 123, Some(WSOL), 490));
    }

    /// Raydium-AMM-v4 shape: the two vaults share a GLOBAL authority that is present in the swap's
    /// accounts but READONLY (the real v4 authority is one PDA shared across every v4 pool). Rule 1
    /// must reject it on writability, or every v4 pool would collapse to one identity; rule 2 then
    /// picks the pool's own `amm` account (writable, not a token account).
    #[test]
    fn pool_state_rejects_a_shared_readonly_vault_authority_and_falls_to_the_structural_rule() {
        let fee_payer = pk(100);
        let authority = pk(50); // shared, readonly: NOT the pool state.
        let amm = pk(60);
        let base_mint = WSOL;
        let token_mint = pk(9);
        // 0 fee_payer, 1 token_program, 2 raydium, 3 amm, 4 authority, 5 base_vault, 6 token_vault,
        // 7 swapper_base, 8 swapper_token.
        let keys = vec![
            fee_payer,
            token_program::SPL_TOKEN,
            program::RAYDIUM_AMM_V4,
            amm,
            authority,
            pk(5),
            pk(6),
            pk(7),
            pk(8),
        ];
        let writable = vec![true, false, false, true, false, true, true, true, true];
        let top = vec![Instruction {
            program_id_index: 2,
            accounts: vec![3, 4, 5, 6, 7, 8],
            data: vec![9],
        }];
        let inner = vec![transfer_ix(7, 5, 1000, 0), transfer_ix(6, 8, 5, 0)];
        let balances = vec![
            tb(5, base_mint, authority, 1_000_000),
            tb(6, token_mint, authority, 1_000_000),
            tb(7, base_mint, fee_payer, 1_000_000),
            tb(8, token_mint, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);

        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1);
        assert_eq!(
            legs[0].pool_state,
            Some(amm),
            "readonly shared authority is disqualified; the amm account wins by rule 2"
        );
    }

    /// pump.fun shape: `fee_recipient` is writable and listed BEFORE the bonding curve in the
    /// instruction's accounts, so the structural rule (rule 2) would wrongly pick it if it ran first.
    /// Rule 1 must win: the bonding curve owns the absorbed vault, so it is elected before rule 2 is
    /// even tried. Deliberately a 6-account synthetic shape: no pump.fun pin in
    /// `POOL_STATE_POSITIONS` matches 6 accounts, so rule 0 never activates here.
    #[test]
    fn pool_state_prefers_the_bonding_curve_over_an_earlier_writable_fee_recipient() {
        let fee_payer = pk(100);
        let fee_recipient = pk(40);
        let bonding_curve = pk(41);
        let mint = pk(9);
        // 0 fee_payer, 1 token_program, 2 pump.fun, 3 fee_recipient, 4 bonding_curve, 5 vault,
        // 6 trader_token.
        let keys = vec![
            fee_payer,
            token_program::SPL_TOKEN,
            PUMP_FUN,
            fee_recipient,
            bonding_curve,
            pk(5),
            pk(6),
        ];
        let writable = vec![true, false, false, true, true, true, true];
        let top = vec![Instruction {
            program_id_index: 2,
            accounts: vec![0, 3, 4, 5, 6, 1],
            data: vec![102, 6, 61, 18, 1, 218, 235, 234], // anchor global:buy
        }];
        let inner = vec![transfer_ix(5, 6, 42, 0)]; // vault -> trader (the token leg of a buy)
        let balances = vec![
            tb(5, mint, bonding_curve, 1_000_000),
            tb(6, mint, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);

        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1);
        assert_eq!(
            legs[0].pool_state,
            Some(bonding_curve),
            "rule 1 (vault owner) wins over the earlier, also-writable fee_recipient"
        );
    }

    /// Neither rule finds a candidate: the shared vault authority is readonly (rule 1 disqualified) and
    /// the only other writable, non-token account in the instruction is the token program itself, which
    /// is excluded as a referenced program id (rule 2 disqualified too). `pool_state` stays `None`.
    #[test]
    fn pool_state_is_none_when_no_account_is_eligible() {
        let fee_payer = pk(100);
        let authority = pk(50); // readonly: disqualifies rule 1.
        let base_mint = WSOL;
        let token_mint = pk(9);
        // 0 fee_payer, 1 token_program, 2 raydium, 3 authority, 4 base_vault, 5 token_vault,
        // 6 swapper_base, 7 swapper_token.
        let keys = vec![
            fee_payer,
            token_program::SPL_TOKEN,
            program::RAYDIUM_AMM_V4,
            authority,
            pk(4),
            pk(5),
            pk(6),
            pk(7),
        ];
        // The token program is (unrealistically) marked writable, to prove rule 2 excludes a
        // referenced program id rather than picking it for lack of any other candidate.
        let writable = vec![true, true, false, false, true, true, true, true];
        let top = vec![Instruction {
            program_id_index: 2,
            accounts: vec![3, 4, 5, 6, 7, 1],
            data: vec![9],
        }];
        let inner = vec![transfer_ix(6, 4, 1000, 0), transfer_ix(5, 7, 5, 0)];
        let balances = vec![
            tb(4, base_mint, authority, 1_000_000),
            tb(5, token_mint, authority, 1_000_000),
            tb(6, base_mint, fee_payer, 1_000_000),
            tb(7, token_mint, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);

        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1);
        assert_eq!(legs[0].pool_state, None);
    }

    /// Meteora DAMM v1 shape: liquidity sits behind a SEPARATE Vault program, so the swap absorbs TWO
    /// vault-nested intermediary PDAs (`a_vault`/`b_vault`), each owning exactly ONE token vault (one
    /// mint). Both are writable and present in the instruction's own accounts, so a rule 1 without the
    /// mint-count check would elect whichever one sorts first - a Vault-program PDA, not the AMM pool.
    /// The pool itself is the instruction's first account (writable, not a token account). Two
    /// single-mint owners must elect NEITHER, falling through to rule 2.
    #[test]
    fn pool_state_rejects_two_single_mint_vault_owners_and_falls_to_the_structural_rule() {
        let fee_payer = pk(100);
        let pool = pk(3);
        let a_vault = pk(4);
        let b_vault = pk(5);
        let a_token_vault = pk(6);
        let b_token_vault = pk(7);
        let trader_wsol = pk(8);
        let trader_usdc = pk(9);
        let usdc = pk(20);
        // 0 fee_payer, 1 token_program, 2 meteora_damm, 3 pool, 4 a_vault, 5 b_vault,
        // 6 a_token_vault, 7 b_token_vault, 8 trader_wsol, 9 trader_usdc.
        let keys = vec![
            fee_payer,
            token_program::SPL_TOKEN,
            program::METEORA_DAMM_V1,
            pool,
            a_vault,
            b_vault,
            a_token_vault,
            b_token_vault,
            trader_wsol,
            trader_usdc,
        ];
        // The pool is the FIRST account of the instruction, exactly as Meteora DAMM v1 lays it out.
        let writable = vec![true, false, false, true, true, true, true, true, true, true];
        let top = vec![Instruction {
            program_id_index: 2,
            accounts: vec![3, 4, 5, 6, 7, 8, 9, 1],
            data: crate::constants::SWAP_DISCRIMINATOR.to_vec(),
        }];
        let inner = vec![
            transfer_ix(8, 6, 1000, 0), // trader wsol -> a_token_vault (in)
            transfer_ix(7, 9, 42, 0),   // b_token_vault -> trader usdc (out)
        ];
        let balances = vec![
            tb(6, WSOL, a_vault, 1_000_000),
            tb(7, usdc, b_vault, 1_000_000),
            tb(8, WSOL, fee_payer, 1_000_000),
            tb(9, usdc, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);

        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1);
        assert_eq!(
            legs[0].pool_state,
            Some(pool),
            "two single-mint vault-nested owners elect nobody; the pool wins by rule 2"
        );
    }

    /// The two prop venues that carry NO `POOL_STATE_POSITIONS` pin resolve their market anyway, on
    /// their real 13-account swap ABIs. That table grows only where real swaps prove the structural
    /// rules wrong; if either ABI shifts so the election lands elsewhere, this fails and a pin
    /// becomes justified.
    ///
    /// The two reach the answer by DIFFERENT rules, which is why both are covered:
    ///
    /// - Riptide's vaults are the market's own associated token accounts, so the absorbed vaults'
    ///   owner IS the market and it is writable: rule 1 elects it outright.
    /// - BinaryFi's vaults are owned by a per-market vault authority that rides the swap READONLY, so
    ///   rule 1 abstains exactly as it does for Raydium v4's shared authority, and rule 2 walks to the
    ///   first writable non-token account - the market at position 2, ahead of the four writable
    ///   token accounts and behind only the readonly config.
    #[test]
    fn riptide_and_binaryfi_elect_their_market_without_a_pin() {
        let fee_payer = pk(100);
        let base_mint = WSOL;
        let quote_mint = USDC;

        // Riptide's 13-account ABI: taker(s,w), market(w), both mints, both taker ATAs, both vaults,
        // both token programs, memo, instructions, jito marker.
        let riptide_market = pk(60);
        let keys = vec![
            fee_payer,                // 0
            program::RIPTIDE,         // 1
            riptide_market,           // 2
            base_mint,                // 3
            quote_mint,               // 4
            pk(10),                   // 5 taker base ata
            pk(11),                   // 6 taker quote ata
            pk(12),                   // 7 base vault
            pk(13),                   // 8 quote vault
            token_program::SPL_TOKEN, // 9
            pk(30),                   // 10
            pk(31),                   // 11
            pk(32),                   // 12
        ];
        let writable = vec![
            true, false, true, false, false, true, true, true, true, false, false, false, false,
        ];
        let top = vec![Instruction {
            program_id_index: 1,
            accounts: vec![0, 2, 3, 4, 5, 6, 7, 8, 9, 9, 10, 11, 12],
            data: hex("02c95acc0000000000010001"), // the real 12-byte tag-2 swap
        }];
        let inner = vec![transfer_ix(5, 7, 1_000, 0), transfer_ix(8, 6, 900, 0)];
        // The vaults are the MARKET's own ATAs - the shape that makes rule 1 eligible.
        let balances = vec![
            tb(7, base_mint, riptide_market, 1_000_000),
            tb(8, quote_mint, riptide_market, 1_000_000),
            tb(5, base_mint, fee_payer, 1_000_000),
            tb(6, quote_mint, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);
        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1, "the tag-2 12-byte body is a registered swap");
        assert_eq!(
            legs[0].pool_state,
            Some(riptide_market),
            "riptide's market owns its own vaults and is writable: rule 1",
        );
        assert_eq!(
            crate::dex::pool_state_position(&program::RIPTIDE, 13),
            None,
            "and it gets there with no pin, which is why none is added",
        );

        // BinaryFi's 13-account ABI: taker(s,ro), config(ro), market(w), vault authority(ro), both
        // mints, both vaults(w), source/dest(w), both token programs, instructions.
        let binaryfi_market = pk(70);
        let vault_authority = pk(71);
        let keys = vec![
            fee_payer,                // 0
            program::BINARYFI,        // 1
            pk(33),                   // 2
            binaryfi_market,          // 3
            vault_authority,          // 4
            base_mint,                // 5
            quote_mint,               // 6
            pk(20),                   // 7 base vault
            pk(21),                   // 8 quote vault
            pk(22),                   // 9 source ata
            pk(23),                   // 10 dest ata
            token_program::SPL_TOKEN, // 11
            pk(31),                   // 12
        ];
        let writable = vec![
            true, false, false, true, false, false, false, true, true, true, true, false, false,
        ];
        let top = vec![Instruction {
            program_id_index: 1,
            accounts: vec![0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 11, 12],
            data: vec![8; 17], // tag 8 at the venue's fixed 17-byte length
        }];
        let inner = vec![transfer_ix(9, 7, 1_000, 0), transfer_ix(8, 10, 900, 0)];
        // The vault authority owns both vaults - but rides READONLY, so rule 1 must abstain.
        let balances = vec![
            tb(7, base_mint, vault_authority, 1_000_000),
            tb(8, quote_mint, vault_authority, 1_000_000),
            tb(9, base_mint, fee_payer, 1_000_000),
            tb(10, quote_mint, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);
        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(legs.len(), 1, "the tag-8 17-byte body is a registered swap");
        assert_eq!(
            legs[0].pool_state,
            Some(binaryfi_market),
            "the readonly vault authority is disqualified; the market wins by rule 2",
        );
        assert_eq!(
            crate::dex::pool_state_position(&program::BINARYFI, 13),
            None,
            "and it gets there with no pin, which is why none is added",
        );
    }

    /// Omnipair is a third venue that resolves its pool with NO `POOL_STATE_POSITIONS` pin, on its
    /// real 14-account `global:swap` ABI: the two vaults are DERIVED PDAs owned by the PAIR itself,
    /// and the pair rides writable at account 0, so rule 1 elects it outright.
    #[test]
    fn omnipair_elects_its_pair_without_a_pin() {
        let fee_payer = pk(100);
        let base_mint = USDC;
        let quote_mint = pk(42);

        // Omnipair's 14-account ABI: pair(w), rate model, futarchy authority, both vaults, both
        // user ATAs, both mints, user(s,w), both token programs, event authority, program id.
        let pair = pk(60);
        let keys = vec![
            fee_payer,                     // 0
            program::OMNIPAIR,             // 1
            pair,                          // 2
            pk(11),                        // 3 rate model
            pk(12),                        // 4 futarchy authority
            pk(13),                        // 5 base vault (derived PDA, owner = pair)
            pk(14),                        // 6 quote vault (derived PDA, owner = pair)
            pk(15),                        // 7 user base ata
            pk(16),                        // 8 user quote ata
            base_mint,                     // 9
            quote_mint,                    // 10
            token_program::SPL_TOKEN,      // 11
            token_program::SPL_TOKEN_2022, // 12
            pk(34),                        // 13
        ];
        let writable = vec![
            true, false, true, false, false, true, true, true, true, false, false, false, false,
            false,
        ];
        let top = vec![Instruction {
            program_id_index: 1,
            accounts: vec![0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 11, 12, 13],
            data: crate::constants::SWAP_DISCRIMINATOR
                .iter()
                .chain(&[0u8; 16])
                .copied()
                .collect(),
        }];
        let inner = vec![transfer_ix(7, 5, 1_000, 0), transfer_ix(6, 8, 900, 0)];
        // The vaults are owned by the PAIR PDA, which is writable in the instruction: rule 1.
        let balances = vec![
            tb(5, base_mint, pair, 1_000_000),
            tb(6, quote_mint, pair, 1_000_000),
            tb(7, base_mint, fee_payer, 1_000_000),
            tb(8, quote_mint, fee_payer, 0),
        ];
        let tx = OwnedTx::new(keys)
            .with_top_level(top)
            .with_inner(inner)
            .with_token_balances(balances)
            .with_writable(writable);
        let legs = decode_swap_legs(&tx, &fee_payer);
        assert_eq!(
            legs.len(),
            1,
            "the Anchor 14-account swap is a registered leg"
        );
        assert_eq!(
            legs[0].pool_state,
            Some(pair),
            "the pair owns its own derived vaults and is writable: rule 1",
        );
        assert_eq!(
            crate::dex::pool_state_position(&program::OMNIPAIR, 14),
            None,
            "and it gets there with no pin, which is why none is added",
        );
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).expect("hex byte"))
            .collect()
    }
}
