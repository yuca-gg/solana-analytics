//! Reads a transaction of an RPC answer (`encoding: "json"`) into the detector's model.

use std::collections::BTreeMap;

use serde_json::Value;
use solana_analytics_arb::{InnerInstruction, Instruction, OwnedTx, TokenBalance};
use solana_pubkey::Pubkey;

#[derive(Debug, thiserror::Error)]
#[error("{0} is missing or not in the \"json\" encoding")]
pub struct AnswerError(&'static str);

pub struct Transaction {
    pub signature: String,
    pub tx: OwnedTx,
    /// The decimals of each token whose balance the transaction lists.
    pub decimals: BTreeMap<Pubkey, u32>,
}

impl Transaction {
    /// `json` has the `transaction` and `meta` of `getTransaction`, or of an entry of `getBlock`.
    pub fn read(json: &Value) -> Result<Self, AnswerError> {
        let (message, meta) = (&json["transaction"]["message"], &json["meta"]);
        let signature = json["transaction"]["signatures"][0]
            .as_str()
            .ok_or(AnswerError("signatures"))?;
        let loaded = &meta["loadedAddresses"];
        let mut keys = list(&message["accountKeys"], pubkey).ok_or(AnswerError("accountKeys"))?;
        for side in ["writable", "readonly"] {
            keys.extend(list_or_empty(&loaded[side], pubkey).ok_or(AnswerError(side))?);
        }
        let balances = |v: &Value| list(v, Value::as_u64);
        let (token_balances, decimals) =
            token_balances(meta).ok_or(AnswerError("a token balance"))?;
        let tx = OwnedTx::new(keys)
            .with_signers(
                index(&message["header"]["numRequiredSignatures"])
                    .ok_or(AnswerError("numRequiredSignatures"))?,
            )
            .with_top_level(
                list(&message["instructions"], instruction).ok_or(AnswerError("instructions"))?,
            )
            .with_inner(inner_instructions(meta).ok_or(AnswerError("innerInstructions"))?)
            .with_token_balances(token_balances)
            .with_log_messages(
                list_or_empty(&meta["logMessages"], |l| l.as_str().map(str::to_owned))
                    .ok_or(AnswerError("logMessages"))?,
            )
            .with_account_balances(
                balances(&meta["preBalances"])
                    .zip(balances(&meta["postBalances"]))
                    .map(|(pre, post)| pre.into_iter().zip(post).collect())
                    .ok_or(AnswerError("preBalances or postBalances"))?,
            )
            .with_fee(meta["fee"].as_u64().ok_or(AnswerError("fee"))?)
            .with_failed(!meta["err"].is_null());
        Ok(Self {
            signature: signature.to_owned(),
            tx,
            decimals,
        })
    }
}

fn list<T>(v: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    v.as_array()?.iter().map(read).collect()
}

/// A field the RPC may leave out or send as null.
fn list_or_empty<T>(v: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    if v.is_null() {
        Some(Vec::new())
    } else {
        list(v, read)
    }
}

fn index(v: &Value) -> Option<u8> {
    v.as_u64()?.try_into().ok()
}

fn pubkey(v: &Value) -> Option<Pubkey> {
    v.as_str()?.parse().ok()
}

fn instruction(v: &Value) -> Option<Instruction> {
    Some(Instruction {
        program_id_index: index(&v["programIdIndex"])?,
        accounts: list(&v["accounts"], index)?,
        data: base58(v["data"].as_str()?)?,
    })
}

fn inner_instructions(meta: &Value) -> Option<Vec<InnerInstruction>> {
    let groups = list_or_empty(&meta["innerInstructions"], |group| {
        let parent_index = index(&group["index"])?;
        list(&group["instructions"], |ix| {
            Some(InnerInstruction {
                parent_index,
                stack_height: index(&ix["stackHeight"]).unwrap_or(2),
                instruction: instruction(ix)?,
            })
        })
    })?;
    Some(groups.into_iter().flatten().collect())
}

/// One entry per token account, with 0 on the side the RPC leaves out (opened or closed here), and
/// the decimals of each mint.
fn token_balances(meta: &Value) -> Option<(Vec<TokenBalance>, BTreeMap<Pubkey, u32>)> {
    let mut out: Vec<TokenBalance> = Vec::new();
    let mut decimals = BTreeMap::new();
    for (side, is_post) in [("preTokenBalances", false), ("postTokenBalances", true)] {
        for b in meta[side].as_array().into_iter().flatten() {
            let account_index = index(&b["accountIndex"])?;
            let mint = pubkey(&b["mint"])?;
            let amount = b["uiTokenAmount"]["amount"].as_str()?.parse().ok()?;
            decimals.insert(
                mint,
                b["uiTokenAmount"]["decimals"].as_u64()?.try_into().ok()?,
            );
            let known = out
                .iter_mut()
                .find(|t| t.account_index == account_index && t.mint == mint);
            match known {
                Some(t) if is_post => t.post = amount,
                _ => out.push(TokenBalance {
                    account_index,
                    mint,
                    owner: pubkey(&b["owner"])?,
                    pre: if is_post { 0 } else { amount },
                    post: if is_post { amount } else { 0 },
                }),
            }
        }
    }
    Some((out, decimals))
}

/// Instruction data and signatures as the RPC writes them. `solana-pubkey` only decodes 32-byte
/// keys.
pub fn base58(s: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut out: Vec<u8> = Vec::new(); // little-endian
    for c in s.bytes() {
        let mut carry = ALPHABET.iter().position(|&a| a == c)?;
        for b in &mut out {
            carry += usize::from(*b) * 58;
            *b = (carry % 256) as u8;
            carry /= 256;
        }
        while carry > 0 {
            out.push((carry % 256) as u8);
            carry /= 256;
        }
    }
    out.extend(s.bytes().take_while(|&c| c == b'1').map(|_| 0));
    out.reverse();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base58_reads_keys_zeros_and_rejects_other_text() {
        let key = Pubkey::from_str_const("96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5");
        assert_eq!(base58(&key.to_string()), Some(key.to_bytes().to_vec()));
        assert_eq!(
            base58("11111111111111111111111111111111"),
            Some(vec![0; 32])
        );
        assert_eq!(base58("2g"), Some(b"a".to_vec()));
        assert_eq!(base58("0OIl"), None);
    }
}
