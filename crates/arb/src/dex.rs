//! DEX swap-instruction registry: which programs are trading venues, how their swap instructions
//! are recognized, and where a venue's pool-state account sits in its swap instruction.
//!
//! A swap is recognized by the pair `(program id, instruction discriminator)`, never by a program
//! merely being touched. The discriminator is the leading bytes of the instruction data: an 8-byte
//! Anchor sighash for Anchor programs, or a short native tag for hand-rolled ones. Many venues share
//! the standard Anchor `swap` discriminator; the program id disambiguates them. A venue whose swap
//! shares its leading tag with a non-swap instruction is matched by tag AND exact data length
//! instead (`LEN_SWAPS`).
//!
//! To add a venue, add one [`Dex`] row to [`DEXES`] with its program id and swap discriminators.
//! Detection ([`match_swap`]), the [`is_dex`] gate and the label all read from it.

use {
    crate::constants::{discriminators, program},
    solana_pubkey::Pubkey,
    std::{collections::HashMap, sync::LazyLock},
};

/// A DEX pool program and how to recognize its swap instructions.
pub struct Dex {
    /// Program id.
    pub program: Pubkey,
    /// Stable venue label.
    pub label: &'static str,
    /// Leading instruction-data byte sequences that mark a swap on this program. A match on any one
    /// means the instruction is a swap. Empty for a venue matched only by `LEN_SWAPS` or by
    /// pool evidence.
    pub swap_discriminators: &'static [&'static [u8]],
}

// Shared Anchor swap discriminators; venue-specific ones are inlined per row.
const ANCHOR_SWAP: &[u8] = &crate::constants::SWAP_DISCRIMINATOR;
const SWAP_V2: &[u8] = &crate::constants::SWAP_V2_DISCRIMINATOR;
const TWO_HOP: &[u8] = &crate::constants::TWO_HOP_SWAP_DISCRIMINATOR;
const TWO_HOP_V2: &[u8] = &crate::constants::TWO_HOP_SWAP_V2_DISCRIMINATOR;
const SWAP2_65: &[u8] = &crate::constants::SWAP2_DISCRIMINATOR;
const ROUTER_BASE_IN: &[u8] = &crate::constants::SWAP_ROUTER_BASE_IN_DISCRIMINATOR;
/// The generic Anchor `buy` / `sell` sighashes, shared by the launchpads that keep the stock
/// instruction names. Matching is program-gated, so the shared bytes never collide across venues.
const ANCHOR_BUY: &[u8] = &[102, 6, 61, 18, 1, 218, 235, 234];
const ANCHOR_SELL: &[u8] = &[51, 230, 133, 164, 1, 127, 131, 173];

/// The DEX registry, grouped by venue family.
pub static DEXES: &[Dex] = &[
    Dex {
        program: program::RAYDIUM_AMM_V4,
        label: "raydium-amm-v4",
        swap_discriminators: &[
            &[discriminators::raydium_amm_v4::SWAP_BASE_IN],
            &[discriminators::raydium_amm_v4::SWAP_BASE_OUT],
            &[discriminators::raydium_amm_v4::SWAP_BASE_IN_V2],
            &[discriminators::raydium_amm_v4::SWAP_BASE_OUT_V2],
        ],
    },
    Dex {
        program: program::RAYDIUM_CPMM,
        label: "raydium-cpmm",
        swap_discriminators: &[
            &discriminators::raydium_cpmm::SWAP_BASE_INPUT,
            &discriminators::raydium_cpmm::SWAP_BASE_OUTPUT,
        ],
    },
    Dex {
        program: program::RAYDIUM_CLMM,
        label: "raydium-clmm",
        swap_discriminators: &[ANCHOR_SWAP, SWAP_V2, ROUTER_BASE_IN],
    },
    Dex {
        program: program::ORCA_WHIRLPOOL,
        label: "orca-whirlpool",
        swap_discriminators: &[ANCHOR_SWAP, SWAP_V2, TWO_HOP, TWO_HOP_V2],
    },
    Dex {
        program: program::METEORA_DLMM,
        label: "meteora-dlmm",
        swap_discriminators: &[
            ANCHOR_SWAP,
            SWAP2_65,
            &discriminators::meteora_dlmm::SWAP_EXACT_OUT,
            &discriminators::meteora_dlmm::SWAP_EXACT_OUT2,
            &discriminators::meteora_dlmm::SWAP_WITH_PRICE_IMPACT,
            &discriminators::meteora_dlmm::SWAP_WITH_PRICE_IMPACT2,
        ],
    },
    Dex {
        program: program::METEORA_DAMM_V1,
        label: "meteora-damm",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: program::METEORA_DAMM_V2,
        label: "meteora-damm-v2",
        swap_discriminators: &[ANCHOR_SWAP, SWAP2_65],
    },
    Dex {
        program: Pubkey::from_str_const("dbcij3LWUppWqq96dh6gJWwBifmcGfLSB5D4DuSMaqN"),
        label: "meteora-dbc",
        swap_discriminators: &[
            ANCHOR_SWAP,
            SWAP2_65,
            // swap2_with_transfer_hook: the Token-2022 transfer-hook pools' swap.
            &[183, 93, 153, 40, 24, 230, 194, 151],
        ],
    },
    Dex {
        program: Pubkey::from_str_const("FUTARELBfJfQ8RDGhg1wdhddq1odMAJUePHFuBYfUxKq"),
        label: "futarchy",
        swap_discriminators: &[&[167, 97, 12, 231, 237, 78, 166, 251]], // spot_swap
    },
    Dex {
        program: program::DNL,
        label: "dnl",
        swap_discriminators: &[&[104, 104, 131, 86, 161, 189, 180, 216]], // swap_exact_in
    },
    Dex {
        program: program::PANCAKE_CLMM,
        label: "pancake",
        swap_discriminators: &[ANCHOR_SWAP, SWAP_V2, ROUTER_BASE_IN],
    },
    // Phoenix v1: tag 0 is the taker `Swap`; the maker orders move no tokens and are not registered.
    // Phoenix's perpetuals program is deliberately absent: a perp taker order moves no tokens.
    Dex {
        program: program::PHOENIX,
        label: "phoenix",
        swap_discriminators: &[&[0]],
    },
    // Deriverse, Scorch, Riptide, TaurusFi, BinaryFi and Flint swaps are matched by tag and exact
    // length in LEN_SWAPS: their post-tag bytes are amounts, so no fixed prefix describes a swap.
    Dex {
        program: program::DERIVERSE,
        label: "deriverse",
        swap_discriminators: &[],
    },
    Dex {
        program: Pubkey::from_str_const("opnb2LAfJYbRMAHHvqjCwQxanZn7ReEHp1k81EohpZb"),
        label: "openbook-v2",
        swap_discriminators: &[&[3, 44, 71, 3, 26, 199, 203, 85]], // place_take_order
    },
    Dex {
        program: Pubkey::from_str_const("SSwpkEEcbUqx4vtoEByFjSkhKdCT862DNVb52nZg1UZ"),
        label: "saber",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: Pubkey::from_str_const("NUMERUNsFCP3kuNmWZuXtm1AaQCPj9uw6Guv2Ekoi5P"),
        label: "perena",
        swap_discriminators: &[&[104, 104, 131, 86, 161, 189, 180, 216]],
    },
    Dex {
        program: program::SCORCH,
        label: "scorch",
        swap_discriminators: &[],
    },
    Dex {
        program: program::PUMPSWAP_AMM,
        label: "pumpswap",
        swap_discriminators: &[
            &discriminators::pumpswap::BUY,
            &discriminators::pumpswap::SELL,
            &discriminators::pumpswap::BUY_EXACT_QUOTE_IN,
            &discriminators::pumpswap::BOOST_BUY_AND_BURN,
        ],
    },
    Dex {
        program: program::SOLFI,
        label: "solfi",
        swap_discriminators: &[&[7]],
    },
    Dex {
        program: program::SOLFI_V2,
        label: "solfi-v2",
        swap_discriminators: &[&[7]],
    },
    // Aquifer and AlphaQ: most of their instructions are price cranks (tags 6 and 11); the swap tags
    // are 1 and 12.
    Dex {
        program: program::AQUIFER,
        label: "aquifer",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: program::ALPHAQ,
        label: "alphaq",
        swap_discriminators: &[&[12]],
    },
    Dex {
        program: Pubkey::from_str_const("FLUXubRmkEi2q6K3Y9kBPg9248ggaZVsoSFhtJHSrm1X"),
        label: "fluxbeam",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: program::FLUX,
        label: "flux",
        swap_discriminators: &[&[3]],
    },
    Dex {
        program: Pubkey::from_str_const("DEXYosS6oEGvk8uCDayvwEZz4qEyDJRf9nFgYCaqPMTm"),
        label: "1dex",
        swap_discriminators: &[&[8, 151, 245, 76, 172, 203, 144, 39]],
    },
    Dex {
        program: Pubkey::from_str_const("9W959DqEETiGZocYWCQPaJ6sBmUzgfxXfqGeTEdp3aQP"),
        label: "orca-v2",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: Pubkey::from_str_const("SSwapUtytfBdBn1b9NUGG6foMVPtcWgpRU32HToDUZr"),
        label: "saros-amm",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: program::STABBLE_WEIGHTED,
        label: "stabble-weighted",
        swap_discriminators: &[ANCHOR_SWAP, SWAP_V2],
    },
    Dex {
        program: Pubkey::from_str_const("Gswppe6ERWKpUTXvRPfXdzHhiCyJvLadVvXGfdpBqcE1"),
        label: "guacswap",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("Dooar9JkhdZ7J3LHN3A7YCuoGRUggXhQaG4kijfLGU2j"),
        label: "dooar",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: program::STABBLE,
        label: "stabble-stable",
        swap_discriminators: &[ANCHOR_SWAP, SWAP_V2],
    },
    Dex {
        program: program::TESSERA,
        label: "tessera-v",
        swap_discriminators: &[&[16]],
    },
    Dex {
        program: program::ZEROFI,
        label: "zerofi",
        swap_discriminators: &[&[6], &[16]],
    },
    Dex {
        program: program::GOONFI,
        label: "goonfi",
        swap_discriminators: &[&[2]],
    },
    Dex {
        program: program::GOONFI_V2,
        label: "goonfi-v2",
        swap_discriminators: &[&[1]],
    },
    // HumidiFi obfuscates its instruction data, so the raw bytes carry no stable prefix to match. The
    // venue registers no discriminator; its swap leg is recovered through the `dex_label` fallback
    // in the leg decoder, which requires real two-mint pool evidence so a crank never reads as a
    // swap.
    Dex {
        program: program::HUMIDIFI,
        label: "humidifi",
        swap_discriminators: &[],
    },
    Dex {
        program: program::INVARIANT,
        label: "invariant",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("2wT8Yq49kHgDzXuPxZSaeLaH1qbmGXtEyPy64bL7aD3c"),
        label: "lifinity-v2",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: program::BYREAL_CLMM,
        label: "byreal-clmm",
        swap_discriminators: &[ANCHOR_SWAP, SWAP_V2],
    },
    Dex {
        program: program::BONKSWAP,
        label: "bonkswap",
        swap_discriminators: &[&discriminators::bonkswap::SWAP],
    },
    Dex {
        program: program::PUMP_FUN,
        label: "pumpfun",
        swap_discriminators: &[
            &discriminators::pumpfun::BUY,
            &discriminators::pumpfun::SELL,
            &discriminators::pumpfun::SELL_V2,
            &discriminators::pumpfun::BUY_EXACT_SOL_IN,
            &discriminators::pumpfun::BUY_V2,
            &discriminators::pumpfun::BUY_EXACT_QUOTE_IN,
            &discriminators::pumpfun::BUY_EXACT_QUOTE_IN_V2,
            &discriminators::pumpfun::SELL_EXACT_SOL_OUT,
            &discriminators::pumpfun::SELL_EXACT_TOKEN_IN,
            &discriminators::pumpfun::BUY_V3,
            &discriminators::pumpfun::SELL_V3,
        ],
    },
    Dex {
        program: program::BISONFI,
        label: "bisonfi",
        swap_discriminators: &[&[2]],
    },
    Dex {
        program: program::FUSION_AMM,
        label: "fusion",
        swap_discriminators: &[ANCHOR_SWAP, TWO_HOP],
    },
    Dex {
        program: program::JUPITER_PERPS,
        label: "jupiter-perp",
        swap_discriminators: &[SWAP2_65, &[139, 141, 238, 197, 41, 211, 172, 19]],
    },
    Dex {
        program: Pubkey::from_str_const("MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms"),
        label: "manifest",
        swap_discriminators: &[&[13]],
    },
    Dex {
        program: program::FUSION_1INCH,
        label: "1inch-fusion",
        swap_discriminators: &[&[168, 96, 183, 163, 92, 10, 40, 160]],
    },
    Dex {
        program: program::QUANT,
        label: "quantum",
        swap_discriminators: &[&[7]],
    },
    Dex {
        program: program::ARCHER,
        label: "archer",
        swap_discriminators: &[&[15]],
    },
    Dex {
        program: program::RIPTIDE,
        label: "riptide",
        swap_discriminators: &[],
    },
    Dex {
        program: program::TAURUSFI,
        label: "taurusfi",
        swap_discriminators: &[],
    },
    Dex {
        program: program::BINARYFI,
        label: "binaryfi",
        swap_discriminators: &[],
    },
    Dex {
        program: program::FLINT,
        label: "flint",
        swap_discriminators: &[],
    },
    Dex {
        program: Pubkey::from_str_const("L6pUpkHtq3CLtJRTrZ9GsBxfweZ8iPS6CnDQMdmcbad"),
        label: "l6pup",
        swap_discriminators: &[&[154, 158, 252, 55, 0, 0, 0, 0]],
    },
    Dex {
        program: Pubkey::from_str_const("okxHJ2MSs2qyGHpoTTYGPTefbVkDFUkqYCL2PdnqPzQ"),
        label: "okx-launch",
        swap_discriminators: &[ANCHOR_BUY, ANCHOR_SELL],
    },
    Dex {
        program: Pubkey::from_str_const("boop8hVGQGqehUK2iVEMEnMrL5RbjywRzHKBmBE7ry4"),
        label: "boop",
        swap_discriminators: &[
            &[138, 127, 14, 91, 38, 87, 115, 105],
            &[109, 61, 40, 187, 230, 176, 135, 174],
        ],
    },
    Dex {
        program: program::HEAVEN,
        label: "heaven",
        swap_discriminators: &[ANCHOR_BUY, ANCHOR_SELL],
    },
    Dex {
        program: Pubkey::from_str_const("MoonCVVNZFSYkqNXP6bxHLPL6QQJiMagDL3qcqUQTrG"),
        label: "moonshot",
        swap_discriminators: &[ANCHOR_BUY, ANCHOR_SELL],
    },
    Dex {
        program: Pubkey::from_str_const("AMM55ShdkoGRB5jVYPjWziwk8m5MpwyDgsMWHaMSQWH6"),
        label: "aldrin",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("CURVGoZn8zycx6FXwwevgBTB2gVvdbGTEpvMJDbgs2t4"),
        label: "aldrin-v2",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("CLMM9tUoggJu2wagPkkqs9eFG4BWhVBZWkP1qv3Sp7tR"),
        label: "crema",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("H8W3ctz92svYg6mkn1UtGfu2aQr2fnUFHM1RhScEtQDt"),
        label: "cropper",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("MSwapi3WhNKMUGm9YrxGhypgUEt7wYQH3ZgG32XoWzH"),
        label: "m-swap",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: program::OMNIPAIR,
        label: "omnipair",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("runnrXXdsSRkdueCRYxKDvSWfv6nAnrG5dcM29qj1HA"),
        label: "runner-rodeo",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("1qbkdrr3z4ryLA7pZykqxvxWPoeifcVKo6ZG9CfkvVE"),
        label: "saros-dlmm",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("CURVEmPpijXDTNdqrA9PGP1io2rkgiVXH26xdXVGLLfz"),
        label: "trends",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("WooFif76YGRNjk1pA8wCsN67aQsD9f9iLsz4NcJ1AVb"),
        label: "woofi",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("6dMXqGZ3ga2dikrYS9ovDXgHGh5RUsb2RTUj6hrQXhk6"),
        label: "stabble-clmm",
        swap_discriminators: &[SWAP_V2],
    },
    Dex {
        program: program::OBRIC_V2,
        label: "obric-v2",
        swap_discriminators: &[SWAP2_65],
    },
    Dex {
        program: Pubkey::from_str_const("GAMMA7meSFWaBXF25oSUgmGRwaW6sCMFLmBNiMSdbHVT"),
        label: "goosefx-gamma",
        swap_discriminators: &[&[239, 82, 192, 187, 160, 26, 223, 223]],
    },
    Dex {
        program: program::HYLO_EXCHANGE,
        label: "hylo-exchange",
        swap_discriminators: &[
            &[167, 111, 84, 179, 69, 7, 135, 48],
            &[184, 75, 99, 100, 153, 64, 243, 68],
            &[70, 153, 236, 141, 152, 102, 238, 157],
        ],
    },
    Dex {
        program: Pubkey::from_str_const("endoLNCKTqDn8gSVnN2hDdpgACUPWHZTwoYnnMybpAT"),
        label: "solayer",
        swap_discriminators: &[&[213, 17, 215, 81, 5, 114, 124, 78]],
    },
    Dex {
        program: program::RAYDIUM_LAUNCHLAB,
        label: "raydium-launchlab",
        swap_discriminators: &[
            &discriminators::raydium_launchlab::BUY_EXACT_IN,
            &discriminators::raydium_launchlab::SELL_EXACT_IN,
            &discriminators::raydium_launchlab::BUY_EXACT_OUT,
            &discriminators::raydium_launchlab::SELL_EXACT_OUT,
        ],
    },
    Dex {
        program: program::DEXLAB,
        label: "dexlab",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: Pubkey::from_str_const("MERLuDFBMmsHnsBPZw2sDQZHvXFMwp8EdjudcU2HKky"),
        label: "mercurial",
        swap_discriminators: &[&[4]],
    },
    Dex {
        program: Pubkey::from_str_const("DjVE6JNiYqPL2QXyCUUh8rNjHrbz9hXHNYt99MQ59qw1"),
        label: "orca-v1",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: Pubkey::from_str_const("PSwapMdSai8tjrEXcxFeQth87xC4rRsa4VA5mhGhXkP"),
        label: "penguin",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: Pubkey::from_str_const("SwaPpA9LAaLfeLi3a68M4DjnLqgtticKg6CnyNwgAC8"),
        label: "token-swap",
        swap_discriminators: &[&[1]],
    },
    Dex {
        program: Pubkey::from_str_const("D3BBjqUdCYuP18fNvvMbPAZ8DpcRi4io2EsYHQawJDag"),
        label: "sentre",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("9tKE7Mbmj4mxDjWatikzGAtkoWosiiZX9y6J4Hfm2R8H"),
        label: "oasis",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("SCHAtsf8mbjyjiv4LkhLKutTf6JnZAbdJKFkXQNMFHZ"),
        label: "sencha",
        swap_discriminators: &[ANCHOR_SWAP],
    },
    Dex {
        program: Pubkey::from_str_const("vrTGoBuy5rYSxAfV3jaRJWHH6nN9WK4NRExGxsk1bCJ"),
        label: "vertigo",
        swap_discriminators: &[ANCHOR_BUY, ANCHOR_SELL],
    },
    Dex {
        program: Pubkey::from_str_const("srAMMzfVHVAtgSJc8iH6CfKzuWuUTzLHVCE81QU1rgi"),
        label: "plasma",
        swap_discriminators: &[&[0]],
    },
    Dex {
        program: Pubkey::from_str_const("3TK9D8aoBFYjYZtKCjciPrVrRStsnvo7KmpcJqDavpaU"),
        label: "kipseli",
        swap_discriminators: &[&[240, 224, 38, 33, 176, 31, 241, 175]],
    },
];

/// Program-id index over [`DEXES`].
static BY_PROGRAM: LazyLock<HashMap<Pubkey, &'static Dex>> =
    LazyLock::new(|| DEXES.iter().map(|d| (d.program, d)).collect());

/// A swap instruction that shares its leading tag with a non-swap instruction on the same program,
/// so only the exact instruction-data length tells them apart.
struct LenSwap {
    program: Pubkey,
    tag: &'static [u8],
    len: usize,
    label: &'static str,
}
/// The length-qualified swaps. A program may have several rows (TaurusFi accepts two lengths, Scorch
/// two tags).
static LEN_SWAPS: &[LenSwap] = &[
    // Manifest's direct swap against the book; other tag-4 instructions (deposit, withdraw) carry
    // other lengths. The order-fill tag 13 is a prefix row in DEXES.
    LenSwap {
        program: Pubkey::from_str_const("MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms"),
        tag: &[4],
        len: 19,
        label: "manifest",
    },
    // Scorch: tag 2 is the Token-2022 safe swap (17 accounts), tag 1 the classic swap (13 accounts);
    // both carry the same 33-byte body.
    LenSwap {
        program: program::SCORCH,
        tag: &[2],
        len: 34,
        label: "scorch",
    },
    LenSwap {
        program: program::SCORCH,
        tag: &[1],
        len: 34,
        label: "scorch",
    },
    // Riptide `SwapExactIn`; its price crank is tag 1 at 529 bytes.
    LenSwap {
        program: program::RIPTIDE,
        tag: &[2],
        len: 12,
        label: "riptide",
    },
    // TaurusFi: 11 bytes without an output floor, 19 with one.
    LenSwap {
        program: program::TAURUSFI,
        tag: &[8],
        len: 11,
        label: "taurusfi",
    },
    LenSwap {
        program: program::TAURUSFI,
        tag: &[8],
        len: 19,
        label: "taurusfi",
    },
    // BinaryFi: a fixed 17-byte body; its price crank is tag 11 at `1 + 10n` bytes, never 17.
    LenSwap {
        program: program::BINARYFI,
        tag: &[8],
        len: 17,
        label: "binaryfi",
    },
    // Flint: a fixed 11-byte body; the maker crank is tag 7.
    LenSwap {
        program: program::FLINT,
        tag: &[0x0b],
        len: 11,
        label: "flint",
    },
    // Deriverse: a fixed 32-byte body; every other instruction on the program moves money through
    // the same vaults without being a trade.
    LenSwap {
        program: program::DERIVERSE,
        tag: &[crate::constants::deriverse::SWAP_TAG],
        len: crate::constants::deriverse::SWAP_DATA_LEN,
        label: "deriverse",
    },
];
/// Program-id index over `LEN_SWAPS`.
static LEN_SWAPS_BY_PROGRAM: LazyLock<HashMap<Pubkey, Vec<&'static LenSwap>>> =
    LazyLock::new(|| {
        let mut m: HashMap<Pubkey, Vec<&'static LenSwap>> = HashMap::new();
        for s in LEN_SWAPS {
            m.entry(s.program).or_default().push(s);
        }
        m
    });

/// True if `id` is a known DEX pool program.
pub fn is_dex(id: &Pubkey) -> bool {
    BY_PROGRAM.contains_key(id)
}

/// Label of a DEX pool program, if known.
pub fn dex_label(id: &Pubkey) -> Option<&'static str> {
    BY_PROGRAM.get(id).map(|d| d.label)
}

/// If `(program_id, data)` is a recognized swap instruction, the venue label.
pub fn match_swap(program_id: &Pubkey, data: &[u8]) -> Option<&'static str> {
    if let Some(dex) = BY_PROGRAM.get(program_id)
        && dex
            .swap_discriminators
            .iter()
            .any(|disc| data.starts_with(disc))
    {
        return Some(dex.label);
    }
    LEN_SWAPS_BY_PROGRAM.get(program_id).and_then(|v| {
        v.iter()
            .find(|s| data.len() == s.len && data.starts_with(s.tag))
            .map(|s| s.label)
    })
}

/// Every registered venue as `(label, program id)`.
pub fn known_dexes() -> impl Iterator<Item = (&'static str, &'static Pubkey)> {
    DEXES.iter().map(|d| (d.label, &d.program))
}

/// A venue whose pool-state account sits at a fixed position within its swap instruction's own
/// accounts, pinned by the venue's ABI. `accounts_len` guards the pin: an instruction with a
/// different account count is a variant the position was never verified against.
struct PoolStatePin {
    program: Pubkey,
    accounts_len: usize,
    /// 0-based index into the swap instruction's own account list.
    position: usize,
}

/// Venues whose pool-state account the leg decoder's structural rules cannot find from the
/// transaction alone: the ABI places other same-program, equally writable accounts ahead of the
/// pool state, or a router's settlement account would be elected instead. Each entry was verified
/// against real swaps at that exact account count.
static POOL_STATE_POSITIONS: &[PoolStatePin] = &[
    PoolStatePin {
        program: program::SCORCH,
        accounts_len: 17,
        position: 15,
    },
    PoolStatePin {
        program: program::SCORCH,
        accounts_len: 13,
        position: 11,
    },
    PoolStatePin {
        program: program::SAROS,
        accounts_len: 10,
        position: 0,
    },
    PoolStatePin {
        program: program::FLUXBEAM,
        accounts_len: 14,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("DjVE6JNiYqPL2QXyCUUh8rNjHrbz9hXHNYt99MQ59qw1"),
        accounts_len: 10,
        position: 0,
    },
    PoolStatePin {
        program: program::ORCA_TOKEN_SWAP_V2,
        accounts_len: 10,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("SwaPpA9LAaLfeLi3a68M4DjnLqgtticKg6CnyNwgAC8"),
        accounts_len: 10,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("Dooar9JkhdZ7J3LHN3A7YCuoGRUggXhQaG4kijfLGU2j"),
        accounts_len: 10,
        position: 0,
    },
    PoolStatePin {
        program: program::DEXLAB,
        accounts_len: 14,
        position: 0,
    },
    PoolStatePin {
        program: program::PUMP_FUN,
        accounts_len: 17,
        position: 3,
    },
    PoolStatePin {
        program: program::PUMP_FUN,
        accounts_len: 18,
        position: 3,
    },
    PoolStatePin {
        program: program::PUMP_FUN,
        accounts_len: 26,
        position: 10,
    },
    PoolStatePin {
        program: program::RAYDIUM_CPMM,
        accounts_len: 13,
        position: 3,
    },
    PoolStatePin {
        program: program::RAYDIUM_LAUNCHLAB,
        accounts_len: 18,
        position: 4,
    },
    PoolStatePin {
        program: program::FUTARCHY,
        accounts_len: 9,
        position: 0,
    },
    PoolStatePin {
        program: program::PHOENIX,
        accounts_len: 9,
        position: 2,
    },
    PoolStatePin {
        program: program::STABBLE,
        accounts_len: 12,
        position: 6,
    },
    PoolStatePin {
        program: program::STABBLE,
        accounts_len: 15,
        position: 8,
    },
    PoolStatePin {
        program: program::STABBLE_WEIGHTED,
        accounts_len: 12,
        position: 6,
    },
    PoolStatePin {
        program: program::STABBLE_WEIGHTED,
        accounts_len: 15,
        position: 8,
    },
    PoolStatePin {
        program: program::ALPHAQ,
        accounts_len: 12,
        position: 2,
    },
    PoolStatePin {
        program: program::ALPHAQ,
        accounts_len: 14,
        position: 2,
    },
    PoolStatePin {
        program: program::ZEROFI,
        accounts_len: 14,
        position: 0,
    },
    PoolStatePin {
        program: program::AQUIFER,
        accounts_len: 16,
        position: 9,
    },
    PoolStatePin {
        program: program::JUPITER_PERPS,
        accounts_len: 16,
        position: 5,
    },
    PoolStatePin {
        program: program::JUPITER_PERPS,
        accounts_len: 20,
        position: 5,
    },
    PoolStatePin {
        program: program::JUPITER_PERPS,
        accounts_len: 26,
        position: 5,
    },
    PoolStatePin {
        program: program::RAYDIUM_AMM_V4,
        accounts_len: 8,
        position: 1,
    },
    PoolStatePin {
        program: program::RAYDIUM_AMM_V4,
        accounts_len: 17,
        position: 1,
    },
    PoolStatePin {
        program: program::RAYDIUM_AMM_V4,
        accounts_len: 18,
        position: 1,
    },
    PoolStatePin {
        program: program::SABER,
        accounts_len: 9,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("MERLuDFBMmsHnsBPZw2sDQZHvXFMwp8EdjudcU2HKky"),
        accounts_len: 9,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("MERLuDFBMmsHnsBPZw2sDQZHvXFMwp8EdjudcU2HKky"),
        accounts_len: 8,
        position: 0,
    },
    PoolStatePin {
        program: program::HYLO_EXCHANGE,
        accounts_len: 14,
        position: 1,
    },
    PoolStatePin {
        program: program::HYLO_EXCHANGE,
        accounts_len: 16,
        position: 1,
    },
    PoolStatePin {
        program: program::FLUXBEAM,
        accounts_len: 15,
        position: 0,
    },
    PoolStatePin {
        program: program::JUPITER_PERPS,
        accounts_len: 17,
        position: 5,
    },
    PoolStatePin {
        program: program::JUPITER_PERPS,
        accounts_len: 22,
        position: 5,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("MSwapi3WhNKMUGm9YrxGhypgUEt7wYQH3ZgG32XoWzH"),
        accounts_len: 24,
        position: 3,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("PSwapMdSai8tjrEXcxFeQth87xC4rRsa4VA5mhGhXkP"),
        accounts_len: 10,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("endoLNCKTqDn8gSVnN2hDdpgACUPWHZTwoYnnMybpAT"),
        accounts_len: 8,
        position: 1,
    },
    PoolStatePin {
        program: program::BISONFI,
        accounts_len: 12,
        position: 1,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms"),
        accounts_len: 13,
        position: 1,
    },
    PoolStatePin {
        program: program::METEORA_DAMM_V1,
        accounts_len: 15,
        position: 0,
    },
    PoolStatePin {
        program: program::METEORA_DAMM_V2,
        accounts_len: 15,
        position: 1,
    },
    PoolStatePin {
        program: program::METEORA_DLMM,
        accounts_len: 16,
        position: 0,
    },
    PoolStatePin {
        program: program::METEORA_DLMM,
        accounts_len: 17,
        position: 0,
    },
    PoolStatePin {
        program: program::METEORA_DLMM,
        accounts_len: 18,
        position: 0,
    },
    PoolStatePin {
        program: program::METEORA_DLMM,
        accounts_len: 19,
        position: 0,
    },
    PoolStatePin {
        program: program::ORCA_WHIRLPOOL,
        accounts_len: 15,
        position: 4,
    },
    PoolStatePin {
        program: program::QUANT,
        accounts_len: 10,
        position: 3,
    },
    PoolStatePin {
        program: program::SOLFI_V2,
        accounts_len: 13,
        position: 1,
    },
    PoolStatePin {
        program: program::TESSERA,
        accounts_len: 12,
        position: 1,
    },
    PoolStatePin {
        program: program::TESSERA,
        accounts_len: 14,
        position: 1,
    },
    PoolStatePin {
        program: program::PUMP_FUN,
        accounts_len: 16,
        position: 3,
    },
    PoolStatePin {
        program: program::PUMP_FUN,
        accounts_len: 29,
        position: 4,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms"),
        accounts_len: 14,
        position: 2,
    },
    PoolStatePin {
        program: program::METEORA_DAMM_V2,
        accounts_len: 14,
        position: 1,
    },
    PoolStatePin {
        program: program::ORCA_WHIRLPOOL,
        accounts_len: 11,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("dbcij3LWUppWqq96dh6gJWwBifmcGfLSB5D4DuSMaqN"),
        accounts_len: 15,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("dbcij3LWUppWqq96dh6gJWwBifmcGfLSB5D4DuSMaqN"),
        accounts_len: 20,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA"),
        accounts_len: 27,
        position: 0,
    },
    PoolStatePin {
        program: program::ARCHER,
        accounts_len: 13,
        position: 1,
    },
    PoolStatePin {
        program: program::ARCHER,
        accounts_len: 15,
        position: 1,
    },
    PoolStatePin {
        program: program::ARCHER,
        accounts_len: 18,
        position: 1,
    },
    PoolStatePin {
        program: program::GOONFI_V2,
        accounts_len: 13,
        position: 1,
    },
    PoolStatePin {
        program: program::GOONFI_V2,
        accounts_len: 14,
        position: 1,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("HpNfyc2Saw7RKkQd8nEL4khUcuPhQ7WwY1B2qjx8jxFq"),
        accounts_len: 12,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("HpNfyc2Saw7RKkQd8nEL4khUcuPhQ7WwY1B2qjx8jxFq"),
        accounts_len: 15,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("HpNfyc2Saw7RKkQd8nEL4khUcuPhQ7WwY1B2qjx8jxFq"),
        accounts_len: 17,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("HpNfyc2Saw7RKkQd8nEL4khUcuPhQ7WwY1B2qjx8jxFq"),
        accounts_len: 18,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("HpNfyc2Saw7RKkQd8nEL4khUcuPhQ7WwY1B2qjx8jxFq"),
        accounts_len: 20,
        position: 2,
    },
    PoolStatePin {
        program: program::RAYDIUM_CLMM,
        accounts_len: 12,
        position: 2,
    },
    PoolStatePin {
        program: program::RAYDIUM_CLMM,
        accounts_len: 13,
        position: 2,
    },
    PoolStatePin {
        program: program::RAYDIUM_CLMM,
        accounts_len: 15,
        position: 2,
    },
    PoolStatePin {
        program: program::RAYDIUM_CLMM,
        accounts_len: 16,
        position: 2,
    },
    PoolStatePin {
        program: program::RAYDIUM_CLMM,
        accounts_len: 17,
        position: 2,
    },
    PoolStatePin {
        program: program::RAYDIUM_CLMM,
        accounts_len: 18,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("REALQqNEomY6cQGZJUGwywTBD2UmDT32rZcNnfxQ5N2"),
        accounts_len: 16,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("REALQqNEomY6cQGZJUGwywTBD2UmDT32rZcNnfxQ5N2"),
        accounts_len: 17,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("REALQqNEomY6cQGZJUGwywTBD2UmDT32rZcNnfxQ5N2"),
        accounts_len: 18,
        position: 2,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("REALQqNEomY6cQGZJUGwywTBD2UmDT32rZcNnfxQ5N2"),
        accounts_len: 19,
        position: 2,
    },
    PoolStatePin {
        program: program::BISONFI,
        accounts_len: 9,
        position: 1,
    },
    PoolStatePin {
        program: program::BISONFI,
        accounts_len: 10,
        position: 1,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA"),
        accounts_len: 23,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA"),
        accounts_len: 25,
        position: 0,
    },
    PoolStatePin {
        program: Pubkey::from_str_const("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA"),
        accounts_len: 26,
        position: 0,
    },
    PoolStatePin {
        program: program::TAURUSFI,
        accounts_len: 14,
        position: 6,
    },
];

/// The pinned pool-state position for `program`'s swap instruction with `accounts_len` accounts, or
/// `None` when the venue is not pinned at that account count.
pub fn pool_state_position(program: &Pubkey, accounts_len: usize) -> Option<usize> {
    POOL_STATE_POSITIONS
        .iter()
        .find(|p| &p.program == program && p.accounts_len == accounts_len)
        .map(|p| p.position)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn key(s: &str) -> Pubkey {
        s.parse().expect("valid base58 id")
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).expect("hex byte"))
            .collect()
    }

    #[test]
    fn matches_swap_by_program_and_discriminator() {
        assert_eq!(
            match_swap(&program::RAYDIUM_AMM_V4, &[9, 0, 0]),
            Some("raydium-amm-v4")
        );
        // A wrong discriminator on a known DEX program is not a swap.
        assert_eq!(match_swap(&program::RAYDIUM_AMM_V4, &[200, 0, 0]), None);
        // An unknown program is never a swap.
        assert_eq!(match_swap(&Pubkey::new_from_array([7u8; 32]), &[9]), None);
    }

    #[test]
    fn anchor_swap_disambiguated_by_program() {
        let lifinity = key("2wT8Yq49kHgDzXuPxZSaeLaH1qbmGXtEyPy64bL7aD3c");
        assert_eq!(match_swap(&lifinity, ANCHOR_SWAP), Some("lifinity-v2"));
        // SolFi swaps with tag 7, not the Anchor sighash.
        assert_eq!(match_swap(&program::SOLFI, ANCHOR_SWAP), None);
        assert_eq!(match_swap(&program::SOLFI, &[7]), Some("solfi"));
    }

    #[test]
    fn meteora_dbc_swap_discriminators_are_pinned() {
        let dbc = program::METEORA_DBC;
        for disc in [
            &crate::constants::SWAP_DISCRIMINATOR[..],
            &crate::constants::SWAP2_DISCRIMINATOR[..],
            &[183, 93, 153, 40, 24, 230, 194, 151][..],
        ] {
            assert_eq!(match_swap(&dbc, disc), Some("meteora-dbc"));
        }
        // The match is on the full 8-byte prefix.
        assert_eq!(
            match_swap(&dbc, &[183, 93, 153, 40, 24, 230, 194, 152]),
            None
        );
    }

    #[test]
    fn raydium_launchlab_registers_all_four_trade_forms_and_nothing_else() {
        let launchlab = program::RAYDIUM_LAUNCHLAB;
        for (name, disc) in [
            ("buy_exact_in", [250, 234, 13, 123, 213, 156, 19, 236]),
            ("sell_exact_in", [149, 39, 222, 155, 211, 124, 152, 26]),
            ("buy_exact_out", [24, 211, 116, 40, 105, 3, 153, 56]),
            ("sell_exact_out", [95, 200, 71, 34, 8, 9, 11, 166]),
        ] {
            assert_eq!(
                match_swap(&launchlab, &disc),
                Some("raydium-launchlab"),
                "{name} must classify as a swap"
            );
        }
        // Instructions that move tokens without being a trade stay invisible.
        for (name, disc) in [
            ("initialize", [175, 175, 109, 31, 13, 152, 155, 237]),
            ("migrate_to_cpswap", [136, 92, 200, 103, 28, 218, 144, 140]),
            ("claim_creator_fee", [26, 97, 138, 203, 132, 171, 141, 252]),
            ("claim_platform_fee", [156, 39, 208, 135, 76, 237, 61, 72]),
        ] {
            assert_eq!(match_swap(&launchlab, &disc), None, "{name} is not a trade");
        }
        assert_eq!(
            match_swap(&launchlab, &[149, 39, 222, 155, 211, 124, 152, 27]),
            None
        );
        // The sighashes are program-gated.
        assert_eq!(
            match_swap(&program::BONKSWAP, &[149, 39, 222, 155, 211, 124, 152, 26]),
            None
        );
    }

    #[test]
    fn scorch_swaps_are_length_qualified() {
        for body in [
            [2, 160, 64, 0, 121, 200, 57, 38],
            [2, 144, 198, 149, 123, 177, 76, 105],
            [1, 195, 5, 135, 33, 35, 104, 184],
            [1, 147, 242, 134, 33, 21, 216, 141],
        ] {
            let mut data = [0u8; 34];
            data[..8].copy_from_slice(&body);
            assert_eq!(match_swap(&program::SCORCH, &data), Some("scorch"));
        }
        assert_eq!(match_swap(&program::SCORCH, &[2u8; 20]), None);
        assert_eq!(match_swap(&program::SCORCH, &[1u8; 20]), None);
    }

    #[test]
    fn taurusfi_swap_tag8_is_length_qualified_at_both_wire_forms() {
        for body in [
            "085abe7704000000000001",
            "0879e81005000000000001",
            "08c37dba030000000001010000000000000001",
            "0880c7e92f0000000001010000000000000001",
        ] {
            assert_eq!(match_swap(&program::TAURUSFI, &hex(body)), Some("taurusfi"));
        }
        assert_eq!(match_swap(&program::TAURUSFI, &[8u8; 12]), None);
        assert_eq!(match_swap(&program::TAURUSFI, &[8u8; 20]), None);
        let mut wrong_tag = hex("08c37dba030000000001010000000000000001");
        wrong_tag[0] = 0x07;
        assert_eq!(match_swap(&program::TAURUSFI, &wrong_tag), None);
    }

    #[test]
    fn binaryfi_swap_tag8_is_length_qualified_at_seventeen_bytes() {
        let body = [
            0x08, 0x40, 0x42, 0x0f, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(match_swap(&program::BINARYFI, &body), Some("binaryfi"));
        assert_eq!(match_swap(&program::BINARYFI, &[8u8; 12]), None);
        assert_eq!(match_swap(&program::BINARYFI, &[8u8; 20]), None);
        let mut wrong_tag = body;
        wrong_tag[0] = 0x04;
        assert_eq!(match_swap(&program::BINARYFI, &wrong_tag), None);
    }

    #[test]
    fn deriverse_swap_tag26_is_length_qualified_at_thirty_two_bytes() {
        let body: [u8; 32] = [
            0x1a, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x08, 0x32, 0xb0, 0x01, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(match_swap(&program::DERIVERSE, &body), Some("deriverse"));
        assert_eq!(match_swap(&program::DERIVERSE, &body[..31]), None);
        assert_eq!(match_swap(&program::DERIVERSE, &[26u8; 33]), None);
        let mut wrong_tag = body;
        wrong_tag[0] = 25;
        assert_eq!(match_swap(&program::DERIVERSE, &wrong_tag), None);
    }

    #[test]
    fn manifest_swap_tag4_is_length_qualified() {
        assert_eq!(match_swap(&program::MANIFEST, &[4u8; 19]), Some("manifest"));
        assert_eq!(match_swap(&program::MANIFEST, &[4u8; 12]), None);
        assert_eq!(
            match_swap(&program::MANIFEST, &[13, 0, 0]),
            Some("manifest")
        );
    }

    #[test]
    fn phoenix_spot_swap_matches_and_its_perps_never_do() {
        assert_eq!(match_swap(&program::PHOENIX, &[0, 2, 1]), Some("phoenix"));
        assert_eq!(match_swap(&program::PHOENIX, &[2]), None);
        assert_eq!(match_swap(&program::PHOENIX, &[16]), None);
        assert_eq!(
            match_swap(
                &program::PHOENIX_PERP,
                &[90, 118, 192, 252, 192, 99, 39, 145]
            ),
            None
        );
    }

    #[test]
    fn kipseli_swap_matches_and_its_price_update_does_not() {
        let kipseli = key("3TK9D8aoBFYjYZtKCjciPrVrRStsnvo7KmpcJqDavpaU");
        let swap = [
            240, 224, 38, 33, 176, 31, 241, 175, 30, 102, 131, 135, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0,
        ];
        assert_eq!(match_swap(&kipseli, &swap), Some("kipseli"));
        assert_eq!(
            match_swap(&kipseli, &[12, 134, 227, 128, 114, 216, 95, 86]),
            None
        );
    }

    #[test]
    fn prop_amm_swap_discriminators_are_pinned() {
        let expected: &[(Pubkey, &[&[u8]])] = &[
            (program::SOLFI_V2, &[&[7]]),
            (program::AQUIFER, &[&[1]]),
            (program::ALPHAQ, &[&[12]]),
            (program::TESSERA, &[&[16]]),
            (program::ZEROFI, &[&[6], &[16]]),
            (program::BISONFI, &[&[2]]),
            (program::OBRIC_V2, &[&[65, 75, 63, 76, 235, 91, 91, 136]]),
        ];
        for &(prog, want) in expected {
            let dex = DEXES
                .iter()
                .find(|d| d.program == prog)
                .expect("registered");
            assert_eq!(dex.swap_discriminators, want, "{} drifted", dex.label);
        }
        let humidifi = DEXES
            .iter()
            .find(|d| d.program == program::HUMIDIFI)
            .expect("humidifi row");
        assert!(humidifi.swap_discriminators.is_empty());
    }

    #[test]
    fn registry_program_ids_are_unique_and_every_row_can_match() {
        let mut seen = HashSet::new();
        for d in DEXES {
            assert!(seen.insert(d.program), "duplicate program id {}", d.program);
            let has_len_swap = LEN_SWAPS_BY_PROGRAM.contains_key(&d.program);
            assert!(
                !d.swap_discriminators.is_empty() || has_len_swap || d.program == program::HUMIDIFI,
                "{} has no way to match a swap",
                d.label
            );
        }
    }

    #[test]
    fn is_dex_and_label_agree() {
        assert!(is_dex(&program::ORCA_WHIRLPOOL));
        assert_eq!(dex_label(&program::ORCA_WHIRLPOOL), Some("orca-whirlpool"));
        assert!(!is_dex(&Pubkey::default()));
        assert_eq!(dex_label(&Pubkey::default()), None);
    }

    #[test]
    fn every_classified_venue_but_scorch_subpool_has_a_dex_row() {
        for (label, program) in known_dexes() {
            assert_ne!(*program, Pubkey::default(), "{label}: placeholder id");
        }
        for p in [
            program::RAYDIUM_AMM_V4,
            program::RAYDIUM_CPMM,
            program::RAYDIUM_CLMM,
            program::PANCAKE_CLMM,
            program::INVARIANT,
            program::BYREAL_CLMM,
            program::ORCA_WHIRLPOOL,
            program::METEORA_DLMM,
            program::METEORA_DAMM_V1,
            program::METEORA_DAMM_V2,
            program::PUMPSWAP_AMM,
            program::FLUXBEAM,
            program::ORCA_TOKEN_SWAP_V2,
            program::SAROS,
            program::DEXLAB,
            program::HUMIDIFI,
            program::SOLFI,
            program::SOLFI_V2,
            program::TESSERA,
            program::OBRIC_V2,
            program::ZEROFI,
            program::GOONFI,
            program::GOONFI_V2,
            program::BISONFI,
            program::ALPHAQ,
            program::AQUIFER,
            program::DNL,
            program::FLUX,
            program::SCORCH,
            program::ARCHER,
            program::RIPTIDE,
            program::TAURUSFI,
            program::BINARYFI,
            program::QUANT,
            program::HEAVEN,
            program::PHOENIX,
            program::DERIVERSE,
        ] {
            assert!(is_dex(&p), "venue {p} has no DEXES row");
        }
    }

    #[test]
    fn no_dex_row_is_also_an_aggregator() {
        for d in DEXES {
            assert!(
                !crate::programs::is_aggregator(&d.program),
                "{} is both a DEX and an aggregator",
                d.label
            );
        }
    }

    #[test]
    fn known_dexes_enumerates_every_registered_venue() {
        let listed: Vec<(&str, &Pubkey)> = known_dexes().collect();
        assert_eq!(listed.len(), 84);
        assert_eq!(listed.len(), DEXES.len());
    }

    /// Each (program, account count) is pinned at most once, so the table's order is irrelevant.
    #[test]
    fn pool_state_pins_are_unique_per_shape() {
        let mut seen = HashSet::new();
        for p in POOL_STATE_POSITIONS {
            assert!(
                seen.insert((p.program, p.accounts_len)),
                "{} pinned twice at {} accounts",
                p.program,
                p.accounts_len
            );
            assert!(p.position < p.accounts_len);
        }
    }

    #[test]
    fn pool_state_position_pins_only_the_verified_shapes() {
        assert_eq!(
            pool_state_position(&program::RAYDIUM_LAUNCHLAB, 18),
            Some(4)
        );
        for unproven in [15, 16, 17, 19] {
            assert_eq!(
                pool_state_position(&program::RAYDIUM_LAUNCHLAB, unproven),
                None
            );
        }
        assert_eq!(pool_state_position(&program::SCORCH, 17), Some(15));
        assert_eq!(pool_state_position(&program::SCORCH, 13), Some(11));
        for unproven in [12, 14, 16] {
            assert_eq!(pool_state_position(&program::SCORCH, unproven), None);
        }
        // The SPL token-swap family: the pool's state account leads the classic 10-account ABI.
        for program in [
            program::SAROS,
            key("DjVE6JNiYqPL2QXyCUUh8rNjHrbz9hXHNYt99MQ59qw1"),
            program::ORCA_TOKEN_SWAP_V2,
            key("SwaPpA9LAaLfeLi3a68M4DjnLqgtticKg6CnyNwgAC8"),
            key("Dooar9JkhdZ7J3LHN3A7YCuoGRUggXhQaG4kijfLGU2j"),
        ] {
            assert_eq!(pool_state_position(&program, 10), Some(0));
            assert_eq!(pool_state_position(&program, 11), None);
        }
        for program in [program::FLUXBEAM, program::DEXLAB] {
            assert_eq!(pool_state_position(&program, 14), Some(0));
            assert_eq!(pool_state_position(&program, 10), None);
        }
        for (program, len, pos) in [
            (program::RAYDIUM_CPMM, 13, 3),
            (program::FUTARCHY, 9, 0),
            (program::PHOENIX, 9, 2),
            (program::ZEROFI, 14, 0),
            (program::AQUIFER, 16, 9),
        ] {
            assert_eq!(pool_state_position(&program, len), Some(pos));
            assert_eq!(pool_state_position(&program, len + 1), None);
        }
        for (len, pos) in [(16, 3), (17, 3), (18, 3), (26, 10), (29, 4)] {
            assert_eq!(pool_state_position(&program::PUMP_FUN, len), Some(pos));
        }
        assert_eq!(pool_state_position(&program::PUMP_FUN, 6), None);
        for program in [program::STABBLE, program::STABBLE_WEIGHTED] {
            assert_eq!(pool_state_position(&program, 12), Some(6));
            assert_eq!(pool_state_position(&program, 15), Some(8));
            assert_eq!(pool_state_position(&program, 13), None);
        }
        for len in [16, 17, 20, 22, 26] {
            assert_eq!(pool_state_position(&program::JUPITER_PERPS, len), Some(5));
        }
        for len in [3, 13] {
            assert_eq!(pool_state_position(&program::JUPITER_PERPS, len), None);
        }
        for len in [8, 17, 18] {
            assert_eq!(pool_state_position(&program::RAYDIUM_AMM_V4, len), Some(1));
        }
        assert_eq!(pool_state_position(&program::RAYDIUM_AMM_V4, 19), None);
        assert_eq!(pool_state_position(&program::SABER, 9), Some(0));
        assert_eq!(pool_state_position(&program::SABER, 8), None);
        // An unpinned program never matches, whatever its account count.
        let crema = key("CLMM9tUoggJu2wagPkkqs9eFG4BWhVBZWkP1qv3Sp7tR");
        for len in [9, 10, 17] {
            assert_eq!(pool_state_position(&crema, len), None);
        }
        for len in [16, 17, 18, 19] {
            assert_eq!(pool_state_position(&program::METEORA_DLMM, len), Some(0));
        }
        assert_eq!(pool_state_position(&program::ORCA_WHIRLPOOL, 15), Some(4));
        assert_eq!(pool_state_position(&program::ORCA_WHIRLPOOL, 11), Some(2));
        assert_eq!(pool_state_position(&program::METEORA_DBC, 15), Some(2));
        assert_eq!(pool_state_position(&program::METEORA_DBC, 20), Some(2));
        for unproven in [18, 19, 21] {
            assert_eq!(pool_state_position(&program::METEORA_DBC, unproven), None);
        }
        for len in [12, 13, 15, 16, 17, 18] {
            assert_eq!(pool_state_position(&program::RAYDIUM_CLMM, len), Some(2));
        }
        for len in [12, 15, 17, 18, 20] {
            assert_eq!(pool_state_position(&program::PANCAKE_CLMM, len), Some(2));
        }
        for len in [16, 17, 18, 19] {
            assert_eq!(pool_state_position(&program::BYREAL_CLMM, len), Some(2));
        }
        for len in [23, 25, 26, 27] {
            assert_eq!(pool_state_position(&program::PUMPSWAP_AMM, len), Some(0));
        }
        assert_eq!(pool_state_position(&program::TAURUSFI, 14), Some(6));
        for unproven in [11, 13, 15] {
            assert_eq!(pool_state_position(&program::TAURUSFI, unproven), None);
        }
    }
}
