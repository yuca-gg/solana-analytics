//! Runs the program on saved RPC answers. The expected amounts were worked out by hand from each
//! transaction's balance changes and token transfers, as the comments show.

use std::{fs, path::Path, process::Command};

fn run(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_solana-arbs"))
        .args(args)
        .output()
        .expect("the program runs");
    let text = if out.status.success() {
        out.stdout
    } else {
        out.stderr
    };
    (
        out.status.success(),
        String::from_utf8(text).expect("UTF-8"),
    )
}

fn example(name: &str) -> String {
    format!("{}/../../examples/{name}.json", env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"))
}

/// Everything printed after the line with the signature.
fn read(file: &str) -> String {
    let (ok, text) = run(&[file]);
    assert!(ok, "{text}");
    text.split_once('\n')
        .expect("more than a line")
        .1
        .to_owned()
}

/// The PumpSwap pool got 36,083,088 lamports and its fee account 8,947: 36,092,035 in. The Orca
/// pool paid 36,263,003. The fee payer's wSOL account rose by the difference, 170,968.
#[test]
fn two_leg_arb() {
    assert_eq!(
        read(&example("two-leg-arb")),
        "\
Arbitrage
Profit  0.000170968 SOL, before network fee and tips
Token   3yEaiiDXzAsvSkEpoksMH6UPMhoMym1bwDTfqyd4pump
Swaps
  1  pumpswap        0.036092035 SOL -> 1652.049014 3yEa..pump
  2  orca-whirlpool  1652.049014 3yEa..pump -> 0.036263003 SOL
"
    );
}

/// 2,929,462 lamports back for 2,905,500: 23,962, what the fee payer's wSOL account rose by.
#[test]
fn three_leg_arb() {
    assert_eq!(
        read(&example("three-leg-arb")),
        "\
Arbitrage
Profit  0.000023962 SOL, before network fee and tips
Token   GodL6KZ9uuUoQwELggtVzQkKmU1LfqmDokPibPeDKkhF
Swaps
  1  meteora-damm-v2  0.0029055 SOL -> 1.21514446505 GodL..KkhF
  2  orca-whirlpool   1.21514446505 GodL..KkhF -> 0.168677 USDC
  3  orca-whirlpool   0.168677 USDC -> 0.002929462 SOL
"
    );
}

#[test]
fn trade_before() {
    assert_eq!(
        read(&example("trade-before")),
        "\
Not an arbitrage
Swaps
  1  pumpswap  732641.755714 9vv3..pump -> 5.012237054 SOL
"
    );
}

/// The wSOL account rose by 21,379,471 and the fee payer lost 20,460,546 lamports, of which 5,000
/// were the network fee and 19,237,023 a tip: 20,160,948. The route made the 21,379,471. The
/// 1,218,523 in between went to two accounts that no public list gives as tip accounts.
#[test]
fn back_run() {
    assert_eq!(
        read(&example("back-run")),
        "\
Arbitrage
Profit  0.020160948 SOL, before network fee and tips
Token   9vv3fTog9tHyUV14QyxoRf1zT8WaerH7pLfCbYj6pump
Swaps
  1  pumpswap      2.286651498 SOL -> 329839.955275 9vv3..pump
  2  meteora-dlmm  329839.955275 9vv3..pump -> 2.308030969 SOL
"
    );
}

/// Two pools, and the fee payer ends with 4,575 units of USDC more. But the co-signer sold
/// 653,490,638 lamports, got the USDC and paid the 4,575 out of it.
#[test]
fn sponsored_swap() {
    assert_eq!(
        read(&example("sponsored-swap")),
        "\
Not an arbitrage
Swaps
  1  orca-whirlpool  0.580626431 SOL -> 33.277479 USDC  (through Jupiter)
  2  orca-whirlpool  0.072864207 SOL -> 4.176223 USDC  (through Jupiter)
"
    );
}

#[test]
fn wash_trade() {
    assert_eq!(
        read(&example("wash-trade")),
        "\
Wash trade, not an arbitrage: it traded in and out of one pool
Token   BjcRmwm8e25RgjkyaFE56fc7bxRgGPw96JUkXRJFEroT
Swaps
  1  raydium-cpmm  0.001745505 SOL -> 99.055154666 BjcR..EroT
  2  raydium-cpmm  99.303540028 BjcR..EroT -> 0.001741143 SOL
"
    );
}

/// The program trades for a wallet that did not sign, over two pools of one venue that share a
/// vault authority. Its wSOL rose by 299,826 - 297,110 = 2,716, which is the profit. The 40,000
/// lamports the fee payer got came out of that wallet, not out of the route.
#[test]
fn arb_of_a_program_wallet() {
    assert_eq!(
        read(&fixture("program-wallet-arb")),
        "\
Arbitrage
Profit  0.000002716 SOL, before network fee and tips
Token   CDkCZXKBotDXhUPZT6U9q47m25rzTEkbAESpyZxipump
Swaps
  1  meteora-damm-v2  0.000000001 SOL -> 0.001734 CDkC..pump
  2  meteora-damm-v2  0.000297109 SOL -> 516.471047 CDkC..pump
  3  pumpswap         516.472781 CDkC..pump -> 0.000299826 SOL
"
    );
}

/// That wallet paid 64,192 units of USDC and got 1,119,920 lamports: a swap, not a cycle. The fee
/// payer got 10,000 lamports from it, its network fee back.
#[test]
fn swap_of_a_program_wallet() {
    assert_eq!(
        read(&fixture("program-wallet-swap")),
        "\
Not an arbitrage
Swaps
  1  meteora-dlmm     0.064192 USDC -> 18.13071 4sWN..FfVs
  2  meteora-damm-v2  1.993996 4sWN..FfVs -> 0.000124702 SOL
  3  meteora-damm-v2  16.136714 4sWN..FfVs -> 0.000995218 SOL
"
    );
}

/// pump.fun moves SOL without a token transfer. The first leg cost the fee payer 43,699 lamports
/// with fees, and the last pool paid 49,867: 6,168, what its wSOL account rose by.
#[test]
fn arb_that_starts_on_pumpfun() {
    assert_eq!(
        read(&fixture("pumpfun-first-leg")),
        "\
Arbitrage
Profit  0.000006168 SOL, before network fee and tips
Token   3tUhqazmvfoNsbbeCJuBc4qbpBizk5qdpmRMrtuSUSjm
Swaps
  1  pumpfun          0.000043158 SOL -> 1543.434611 CHmT..pump
  2  pumpswap         1218.633622 CHmT..pump -> 68971.170634 3tUh..USjm
  3  pumpswap         324.800989 CHmT..pump -> 586.292286 8GNJ..yxg1
  4  pumpswap         68971.170634 3tUh..USjm -> 2432.633229 8GNJ..yxg1
  5  meteora-damm-v2  3018.925515 8GNJ..yxg1 -> 0.000049867 SOL
"
    );
}

/// 110,604,489 lamports went into a pool of an unknown program for the token, and 113,908,488 came
/// back for it: 3,303,999.
#[test]
fn arb_with_a_pool_that_does_not_decode() {
    assert_eq!(
        read(&fixture("pumpfun-last-leg")),
        "\
Arbitrage
Profit  0.003303999 SOL, before network fee and tips
Token   5EXxJQ7cM7UmHiLbHWicT66RTtfM8AMqq4J3ibuhpump
Swaps
  1  pumpfun  1059348.221209 5EXx..pump -> 0.115350369 SOL
     and another pool, on a DEX this program does not decode
"
    );
}

/// The token went straight from its holder to the curve, and the holder got the SOL less 2,010,001
/// lamports for the fee payer, which spent 2,010,001 to land it.
#[test]
fn sale_sent_for_the_holder() {
    assert_eq!(
        read(&fixture("pumpfun-sale-for-holder")),
        "\
Not an arbitrage
Swaps
  1  pumpfun  3515174.096617 HVqW..pump -> 0.196740738 SOL
"
    );
}

/// A `getBlock` answer made of the examples: one line for each arbitrage, and the totals.
#[test]
fn block() {
    let names = ["two-leg-arb", "trade-before", "back-run", "wash-trade"];
    let txs = names.map(|name| {
        let answer = fs::read_to_string(example(name)).expect("the example");
        let mut answer: serde_json::Value = serde_json::from_str(&answer).expect("JSON");
        answer["result"].take()
    });
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("block.json");
    let block = serde_json::json!({"result": {"transactions": txs}});
    fs::write(&file, block.to_string()).expect("written");
    let (ok, text) = run(&[file.to_str().expect("UTF-8")]);
    assert!(ok, "{text}");
    // 170,968 + 20,160,948 = 20,331,916.
    assert_eq!(
        text,
        "\
SIGNATURE  PROFIT  ROUTE  TOKEN
3t1XwixqSpcU7UydMQhBfxfGB6R6WBEj9GjQ8TE8QZ9VfWn9mMtt27bDJKZvjeVm9ZtMLRPVnRDsLktRUchaWE2V  0.000170968 SOL  pumpswap > orca-whirlpool  3yEaiiDXzAsvSkEpoksMH6UPMhoMym1bwDTfqyd4pump
21ya1cgkXG9Y2TpHtPC79TFb8k26JcLdhqpTCdTzb4mqV48rLQGQF3qER6b2bQemyC5gCpRMZjKx7Ds7KBQrSGqq  0.020160948 SOL  pumpswap > meteora-dlmm  9vv3fTog9tHyUV14QyxoRf1zT8WaerH7pLfCbYj6pump

4 transactions, 4 with swaps: 2 arbitrages, 1 wash trades
Total profit 0.020331916 SOL, before network fees and tips
"
    );
}

#[test]
fn errors_say_what_to_do() {
    let error = |args: &[&str]| {
        let (ok, text) = run(args);
        assert!(!ok, "{text}");
        text
    };
    assert!(error(&[]).contains("Usage:"));
    assert!(error(&["--rpc"]).contains("--rpc needs a URL"));
    assert!(error(&["--what"]).contains("unknown option --what"));
    assert!(error(&["1", "2"]).contains("give one"));
    assert!(error(&["3t1XwixqSpcU7Uyd"]).contains("not a transaction signature"));
    // Port 9 (discard) of this machine: nothing listens there.
    assert!(error(&["--rpc", "http://127.0.0.1:9", "1"]).contains("cannot reach the RPC"));
    let not_json = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    assert!(error(&[not_json]).contains("not the JSON of an RPC answer"));
}
