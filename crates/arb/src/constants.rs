//! Program ids, mints and instruction discriminators the decoder recognizes venues by. Every id
//! here is a public mainnet address.

/// Anchor `swap` discriminator, `sha256("global:swap")[..8]`, shared by most Anchor AMMs.
pub const SWAP_DISCRIMINATOR: [u8; 8] = [248, 198, 158, 145, 225, 117, 135, 200];

/// Anchor `swap_v2` discriminator, `sha256("global:swap_v2")[..8]` (the Token-2022 aware swap).
pub const SWAP_V2_DISCRIMINATOR: [u8; 8] = [43, 4, 237, 11, 26, 201, 30, 98];

/// Anchor `swap2` discriminator, `sha256("global:swap2")[..8]`.
pub const SWAP2_DISCRIMINATOR: [u8; 8] = [65, 75, 63, 76, 235, 91, 91, 136];

/// Anchor `two_hop_swap` discriminator, `sha256("global:two_hop_swap")[..8]`.
pub const TWO_HOP_SWAP_DISCRIMINATOR: [u8; 8] = [195, 96, 237, 108, 68, 162, 219, 230];

/// Anchor `two_hop_swap_v2` discriminator, `sha256("global:two_hop_swap_v2")[..8]`.
pub const TWO_HOP_SWAP_V2_DISCRIMINATOR: [u8; 8] = [186, 143, 209, 29, 254, 2, 194, 117];

/// Anchor `swap_router_base_in` discriminator, the Raydium CLMM family's router entrypoint.
pub const SWAP_ROUTER_BASE_IN_DISCRIMINATOR: [u8; 8] = [69, 125, 115, 218, 245, 186, 242, 196];

/// Per-venue instruction discriminators for recognizing a swap or a pool-maintenance instruction.
pub mod discriminators {
    /// Meteora DLMM swap variants.
    pub mod meteora_dlmm {
        pub const SWAP: [u8; 8] = crate::constants::SWAP_DISCRIMINATOR;
        pub const SWAP2: [u8; 8] = crate::constants::SWAP2_DISCRIMINATOR;
        pub const SWAP_EXACT_OUT: [u8; 8] = [250, 73, 101, 33, 38, 207, 75, 184];
        pub const SWAP_EXACT_OUT2: [u8; 8] = [43, 215, 247, 132, 137, 60, 243, 81];
        pub const SWAP_WITH_PRICE_IMPACT: [u8; 8] = [56, 173, 230, 208, 173, 228, 156, 205];
        pub const SWAP_WITH_PRICE_IMPACT2: [u8; 8] = [74, 98, 192, 214, 177, 51, 75, 51];
    }

    /// Raydium AMM v4 single-byte instruction tags.
    pub mod raydium_amm_v4 {
        pub const SWAP_BASE_IN: u8 = 9;
        pub const SWAP_BASE_OUT: u8 = 11;
        pub const SWAP_BASE_IN_V2: u8 = 16;
        pub const SWAP_BASE_OUT_V2: u8 = 17;
    }

    /// Raydium CPMM swap variants.
    pub mod raydium_cpmm {
        pub const SWAP_BASE_INPUT: [u8; 8] = [143, 190, 90, 218, 196, 30, 51, 222];
        pub const SWAP_BASE_OUTPUT: [u8; 8] = [55, 217, 98, 86, 163, 74, 180, 173];
    }

    /// Raydium LaunchLab trade entrypoints, `sha256("global:<name>")[..8]`. All four take the same
    /// account list, so the discriminator is what separates them.
    pub mod raydium_launchlab {
        pub const BUY_EXACT_IN: [u8; 8] = [250, 234, 13, 123, 213, 156, 19, 236];
        pub const SELL_EXACT_IN: [u8; 8] = [149, 39, 222, 155, 211, 124, 152, 26];
        pub const BUY_EXACT_OUT: [u8; 8] = [24, 211, 116, 40, 105, 3, 153, 56];
        pub const SELL_EXACT_OUT: [u8; 8] = [95, 200, 71, 34, 8, 9, 11, 166];
    }

    /// BonkSwap's `swap`, the stock Anchor `global:swap` sighash.
    pub mod bonkswap {
        pub const SWAP: [u8; 8] = [248, 198, 158, 145, 225, 117, 135, 200];
    }

    /// pump.fun bonding-curve trade entrypoints.
    pub mod pumpfun {
        pub const BUY: [u8; 8] = [102, 6, 61, 18, 1, 218, 235, 234];
        pub const SELL: [u8; 8] = [51, 230, 133, 164, 1, 127, 131, 173];
        pub const BUY_EXACT_QUOTE_IN: [u8; 8] = [198, 46, 21, 82, 180, 217, 232, 112];
        pub const SELL_V2: [u8; 8] = [93, 246, 130, 60, 231, 233, 64, 178];
        pub const BUY_EXACT_SOL_IN: [u8; 8] = [56, 252, 116, 8, 158, 223, 205, 95];
        pub const BUY_V2: [u8; 8] = [184, 23, 238, 97, 103, 197, 211, 61];
        pub const BUY_EXACT_QUOTE_IN_V2: [u8; 8] = [194, 171, 28, 70, 104, 77, 91, 47];
        pub const SELL_EXACT_SOL_OUT: [u8; 8] = [225, 180, 236, 35, 253, 152, 85, 124];
        pub const SELL_EXACT_TOKEN_IN: [u8; 8] = [150, 65, 18, 13, 50, 173, 193, 152];
        pub const BUY_V3: [u8; 8] = [7, 5, 29, 196, 245, 23, 101, 80];
        pub const SELL_V3: [u8; 8] = [28, 146, 222, 119, 38, 196, 105, 213];
    }

    /// PumpSwap (the pump.fun AMM) swap variants.
    pub mod pumpswap {
        pub const BUY: [u8; 8] = [102, 6, 61, 18, 1, 218, 235, 234];
        pub const BUY_EXACT_QUOTE_IN: [u8; 8] = [198, 46, 21, 82, 180, 217, 232, 112];
        pub const SELL: [u8; 8] = [51, 230, 133, 164, 1, 127, 131, 173];
        /// `boost_buy_and_burn`: the protocol buys from the pool's boost vault and burns the base.
        pub const BOOST_BUY_AND_BURN: [u8; 8] = [105, 68, 6, 175, 0, 7, 35, 162];
    }

    /// Pool-maintenance discriminators (liquidity and positions). None of these is a swap.
    pub mod liquidity {
        /// Meteora DLMM add/remove-liquidity variants.
        pub mod meteora_dlmm {
            pub const ADD_LIQUIDITY: [u8; 8] = [181, 157, 89, 67, 143, 182, 52, 72];
            pub const ADD_LIQUIDITY2: [u8; 8] = [228, 162, 78, 28, 70, 219, 116, 115];
            pub const ADD_LIQUIDITY_BY_STRATEGY: [u8; 8] = [7, 3, 150, 127, 148, 40, 61, 200];
            pub const ADD_LIQUIDITY_BY_STRATEGY2: [u8; 8] = [3, 221, 149, 218, 111, 141, 118, 213];
            pub const ADD_LIQUIDITY_BY_STRATEGY_ONE_SIDE: [u8; 8] =
                [41, 5, 238, 175, 100, 225, 6, 205];
            pub const ADD_LIQUIDITY_BY_WEIGHT: [u8; 8] = [28, 140, 238, 99, 231, 162, 21, 149];
            pub const ADD_LIQUIDITY_ONE_SIDE: [u8; 8] = [94, 155, 103, 151, 70, 95, 220, 165];
            pub const ADD_LIQUIDITY_ONE_SIDE_PRECISE: [u8; 8] =
                [161, 194, 103, 84, 171, 71, 250, 154];
            pub const ADD_LIQUIDITY_ONE_SIDE_PRECISE2: [u8; 8] =
                [33, 51, 163, 201, 117, 98, 125, 231];
            pub const REMOVE_ALL_LIQUIDITY: [u8; 8] = [10, 51, 61, 35, 112, 105, 24, 85];
            pub const REMOVE_LIQUIDITY2: [u8; 8] = [230, 215, 82, 127, 241, 101, 227, 146];
            pub const REMOVE_LIQUIDITY_BY_RANGE: [u8; 8] = [26, 82, 102, 152, 240, 74, 105, 26];
            pub const REMOVE_LIQUIDITY_BY_RANGE2: [u8; 8] = [204, 2, 195, 145, 53, 145, 145, 205];
            /// Every add/remove-liquidity discriminator for this venue.
            pub const ALL: [[u8; 8]; 13] = [
                ADD_LIQUIDITY,
                ADD_LIQUIDITY2,
                ADD_LIQUIDITY_BY_STRATEGY,
                ADD_LIQUIDITY_BY_STRATEGY2,
                ADD_LIQUIDITY_BY_STRATEGY_ONE_SIDE,
                ADD_LIQUIDITY_BY_WEIGHT,
                ADD_LIQUIDITY_ONE_SIDE,
                ADD_LIQUIDITY_ONE_SIDE_PRECISE,
                ADD_LIQUIDITY_ONE_SIDE_PRECISE2,
                REMOVE_ALL_LIQUIDITY,
                REMOVE_LIQUIDITY2,
                REMOVE_LIQUIDITY_BY_RANGE,
                REMOVE_LIQUIDITY_BY_RANGE2,
            ];
        }

        /// Orca Whirlpool increase/decrease-liquidity variants.
        pub mod orca_whirlpool {
            pub const INCREASE_LIQUIDITY: [u8; 8] = [46, 156, 243, 118, 13, 205, 251, 178];
            pub const INCREASE_LIQUIDITY_V2: [u8; 8] = [133, 29, 89, 223, 69, 238, 176, 10];
            pub const DECREASE_LIQUIDITY: [u8; 8] = [160, 38, 208, 111, 104, 91, 44, 1];
            pub const DECREASE_LIQUIDITY_V2: [u8; 8] = [58, 127, 188, 62, 79, 82, 196, 96];
            /// Every increase/decrease-liquidity discriminator for this venue.
            pub const ALL: [[u8; 8]; 4] = [
                INCREASE_LIQUIDITY,
                INCREASE_LIQUIDITY_V2,
                DECREASE_LIQUIDITY,
                DECREASE_LIQUIDITY_V2,
            ];
        }

        /// The Raydium CLMM family (Raydium, Pancake and Byreal CLMM share one codebase). The
        /// increase/decrease instruction names match Orca Whirlpool's, so their sighashes are the
        /// same bytes.
        pub mod raydium_clmm {
            pub const INCREASE_LIQUIDITY: [u8; 8] = super::orca_whirlpool::INCREASE_LIQUIDITY;
            pub const INCREASE_LIQUIDITY_V2: [u8; 8] = super::orca_whirlpool::INCREASE_LIQUIDITY_V2;
            pub const DECREASE_LIQUIDITY: [u8; 8] = super::orca_whirlpool::DECREASE_LIQUIDITY;
            pub const DECREASE_LIQUIDITY_V2: [u8; 8] = super::orca_whirlpool::DECREASE_LIQUIDITY_V2;
            pub const OPEN_POSITION: [u8; 8] = [135, 128, 47, 77, 15, 152, 240, 49];
            pub const OPEN_POSITION_V2: [u8; 8] = [77, 184, 74, 214, 112, 86, 241, 199];
            pub const OPEN_POSITION_WITH_TOKEN22_NFT: [u8; 8] =
                [77, 255, 174, 82, 125, 29, 201, 46];
            pub const CLOSE_POSITION: [u8; 8] = [123, 134, 81, 0, 49, 68, 98, 98];
            /// Every pool-maintenance discriminator for the family.
            pub const ALL: [[u8; 8]; 8] = [
                INCREASE_LIQUIDITY,
                INCREASE_LIQUIDITY_V2,
                DECREASE_LIQUIDITY,
                DECREASE_LIQUIDITY_V2,
                OPEN_POSITION,
                OPEN_POSITION_V2,
                OPEN_POSITION_WITH_TOKEN22_NFT,
                CLOSE_POSITION,
            ];
        }

        /// Meteora DLMM position-fee claims: a claim moves pool reserves but is not a trade.
        pub mod meteora_dlmm_fees {
            pub const CLAIM_FEE: [u8; 8] = [169, 32, 79, 137, 136, 232, 70, 137];
            pub const CLAIM_FEE2: [u8; 8] = [112, 191, 101, 171, 28, 144, 127, 187];
            pub const ALL: [[u8; 8]; 2] = [CLAIM_FEE, CLAIM_FEE2];
        }
    }
}

/// Deriverse's spot swap: tag 26 at a fixed 32-byte body.
pub mod deriverse {
    pub const SWAP_TAG: u8 = 26;
    pub const SWAP_DATA_LEN: usize = 32;
}

/// Mainnet program ids.
pub mod program {
    use solana_pubkey::Pubkey;

    // Standard DEXes.
    pub const RAYDIUM_AMM_V4: Pubkey =
        Pubkey::from_str_const("675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8");
    pub const RAYDIUM_CPMM: Pubkey =
        Pubkey::from_str_const("CPMMoo8L3F4NbTegBCKVNunggL7H1ZpdTHKxQB5qKP1C");
    pub const RAYDIUM_CLMM: Pubkey =
        Pubkey::from_str_const("CAMMCzo5YL8w4VFF8KVHrK22GGUsp5VTaW7grrKgrWqK");
    pub const RAYDIUM_LAUNCHLAB: Pubkey =
        Pubkey::from_str_const("LanMV9sAd7wArD4vJFi2qDdfnVhFxYSUg6eADduJ3uj");
    pub const PANCAKE_CLMM: Pubkey =
        Pubkey::from_str_const("HpNfyc2Saw7RKkQd8nEL4khUcuPhQ7WwY1B2qjx8jxFq");
    pub const BYREAL_CLMM: Pubkey =
        Pubkey::from_str_const("REALQqNEomY6cQGZJUGwywTBD2UmDT32rZcNnfxQ5N2");
    pub const INVARIANT: Pubkey =
        Pubkey::from_str_const("HyaB3W9q6XdA5xwpU4XnSZV94htfmbmqJXZcEbRaJutt");
    pub const SABER: Pubkey = Pubkey::from_str_const("SSwpkEEcbUqx4vtoEByFjSkhKdCT862DNVb52nZg1UZ");
    pub const STABBLE: Pubkey =
        Pubkey::from_str_const("swapNyd8XiQwJ6ianp9snpu4brUqFxadzvHebnAXjJZ");
    pub const STABBLE_WEIGHTED: Pubkey =
        Pubkey::from_str_const("swapFpHZwjELNnjvThjajtiVmkz3yPQEHjLtka2fwHW");
    pub const ORCA_WHIRLPOOL: Pubkey =
        Pubkey::from_str_const("whirLbMiicVdio4qvUfM5KAg6Ct8VwpYzGff3uctyCc");
    pub const FUSION_AMM: Pubkey =
        Pubkey::from_str_const("fUSioN9YKKSa3CUC2YUc4tPkHJ5Y6XW1yz8y6F7qWz9");
    pub const METEORA_DLMM: Pubkey =
        Pubkey::from_str_const("LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo");
    pub const METEORA_DAMM_V1: Pubkey =
        Pubkey::from_str_const("Eo7WjKq67rjJQSZxS6z3YkapzY3eMj6Xy8X5EQVn5UaB");
    pub const METEORA_DAMM_V2: Pubkey =
        Pubkey::from_str_const("cpamdpZCGKUy5JxQXB4dcpGPiikHawvSWAd6mEn1sGG");
    pub const METEORA_DBC: Pubkey =
        Pubkey::from_str_const("dbcij3LWUppWqq96dh6gJWwBifmcGfLSB5D4DuSMaqN");
    pub const PUMP_FUN: Pubkey =
        Pubkey::from_str_const("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P");
    pub const PUMPSWAP_AMM: Pubkey =
        Pubkey::from_str_const("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA");
    pub const FLUXBEAM: Pubkey =
        Pubkey::from_str_const("FLUXubRmkEi2q6K3Y9kBPg9248ggaZVsoSFhtJHSrm1X");
    pub const ORCA_TOKEN_SWAP_V2: Pubkey =
        Pubkey::from_str_const("9W959DqEETiGZocYWCQPaJ6sBmUzgfxXfqGeTEdp3aQP");
    pub const SAROS: Pubkey = Pubkey::from_str_const("SSwapUtytfBdBn1b9NUGG6foMVPtcWgpRU32HToDUZr");
    pub const DEXLAB: Pubkey =
        Pubkey::from_str_const("DSwpgjMvXhtGn6BsbqmacdBZyfLj6jSWf3HJpdJtmg6N");
    pub const ALDRIN_V2: Pubkey =
        Pubkey::from_str_const("CURVGoZn8zycx6FXwwevgBTB2gVvdbGTEpvMJDbgs2t4");
    pub const ONEDEX: Pubkey =
        Pubkey::from_str_const("DEXYosS6oEGvk8uCDayvwEZz4qEyDJRf9nFgYCaqPMTm");
    pub const FUTARCHY: Pubkey =
        Pubkey::from_str_const("FUTARELBfJfQ8RDGhg1wdhddq1odMAJUePHFuBYfUxKq");
    pub const BONKSWAP: Pubkey =
        Pubkey::from_str_const("BSwp6bEBihVLdqJRKGgzjcGLHkcTuzmSo1TQkHepzH8p");
    pub const PHOENIX: Pubkey =
        Pubkey::from_str_const("PhoeNiXZ8ByJGLkxNfZRnkUfjvmuYqLR89jjFHGqdXY");
    /// Phoenix's perpetuals venue. Not a spot DEX: a perp taker order moves no tokens.
    pub const PHOENIX_PERP: Pubkey =
        Pubkey::from_str_const("EtrnLzgbS7nMMy5fbD42kXiUzGg8XQzJ972Xtk1cjWih");
    pub const DERIVERSE: Pubkey =
        Pubkey::from_str_const("DRVSpZ2YUYYKgZP8XtLhAGtT1zYSCKzeHfb4DgRnrgqD");
    pub const OMNIPAIR: Pubkey =
        Pubkey::from_str_const("omnixgS8fnqHfCcTGKWj6JtKjzpJZ1Y5y9pyFkQDkYE");
    pub const JUPITER_PERPS: Pubkey =
        Pubkey::from_str_const("PERPHjGBqRHArX4DySjwM6UJHiR3sWAatqfdBS2qQJu");
    pub const HYLO_EXCHANGE: Pubkey =
        Pubkey::from_str_const("HYEXCHtHkBagdStcJCp3xbbb9B7sdMdWXFNj6mdsG4hn");
    pub const FUSION_1INCH: Pubkey =
        Pubkey::from_str_const("HNarfxC3kYMMhFkxUFeYb8wHVdPzY5t9pupqW5fL2meM");

    // Proprietary market-maker AMMs.
    pub const HUMIDIFI: Pubkey =
        Pubkey::from_str_const("9H6tua7jkLhdm3w8BvgpTn5LZNU7g4ZynDmCiNN3q6Rp");
    pub const SOLFI: Pubkey = Pubkey::from_str_const("SoLFiHG9TfgtdUXUjWAxi3LtvYuFyDLVhBWxdMZxyCe");
    pub const SOLFI_V2: Pubkey =
        Pubkey::from_str_const("SV2EYYJyRz2YhfXwXnhNAevDEui5Q6yrfyo13WtupPF");
    pub const OBRIC_V2: Pubkey =
        Pubkey::from_str_const("obriQD1zbpyLz95G5n7nJe6a4DPjpFwa5XYPoNm113y");
    pub const BISONFI: Pubkey =
        Pubkey::from_str_const("BiSoNHVpsVZW2F7rx2eQ59yQwKxzU5NvBcmKshCSUypi");
    pub const TESSERA: Pubkey =
        Pubkey::from_str_const("TessVdML9pBGgG9yGks7o4HewRaXVAMuoVj4x83GLQH");
    pub const ZEROFI: Pubkey =
        Pubkey::from_str_const("ZERor4xhbUycZ6gb9ntrhqscUcZmAbQDjEAtCf4hbZY");
    pub const GOONFI: Pubkey =
        Pubkey::from_str_const("goonERTdGsjnkZqWuVjs73BZ3Pb9qoCUdBUL17BnS5j");
    pub const GOONFI_V2: Pubkey =
        Pubkey::from_str_const("goonuddtQRrWqqn5nFyczVKaie28f3kDkHWkHtURSLE");
    pub const ALPHAQ: Pubkey =
        Pubkey::from_str_const("ALPHAQmeA7bjrVuccPsYPiCvsi428SNwte66Srvs4pHA");
    pub const AQUIFER: Pubkey =
        Pubkey::from_str_const("AQU1FRd7papthgdrwPTTq5JacJh8YtwEXaBfKU3bTz45");
    pub const DNL: Pubkey = Pubkey::from_str_const("DNL1tgEj3nJovHw9jtyCCQD3arssCJzkmpDizknwzey4");
    pub const FLUX: Pubkey = Pubkey::from_str_const("FLUX6xBayGxLX9UcimVRxXFMHH6q43mAbRvDzSpCsvfK");
    pub const SCORCH: Pubkey =
        Pubkey::from_str_const("SCoRcH8c2dpjvcJD6FiPbCSQyQgu3PcUAWj2Xxx3mqn");
    /// The Scorch sub-pool program, CPI'd by [`SCORCH`]; not a venue on its own.
    pub const SCORCH_SUBPOOL: Pubkey =
        Pubkey::from_str_const("ojh19ojaKduoJZuaJADhcVGp4xt1TcdAvZmpVsCorch");
    pub const ARCHER: Pubkey =
        Pubkey::from_str_const("Archer8kgiavM61GyusMzaaS2ft5sALtNsD1HxkUPMhy");
    pub const RIPTIDE: Pubkey =
        Pubkey::from_str_const("riptK81hDxhe5pW5jSzSM9iRA8azgEgLJ4dXkPtBS7j");
    pub const TAURUSFI: Pubkey =
        Pubkey::from_str_const("9VX8EKBg6vM6tA68xaDsPkbrx26XConZjkQmhVApUptc");
    pub const BINARYFI: Pubkey =
        Pubkey::from_str_const("B72M6nyCLFgWiJtAN4naUTminMiTmyGcEqQHXwVeRdht");
    pub const FLINT: Pubkey = Pubkey::from_str_const("FLiNTXPwppyoJabCoxc2uiiRygAHpmMXajiDXo2Ub1z");
    pub const QUANT: Pubkey = Pubkey::from_str_const("QuaNtZsgYRe5Z9Bk4LZ4cTD9tbkVoyCNf1R2BN9bBDv");
    pub const HEAVEN: Pubkey =
        Pubkey::from_str_const("HEAVENoP2qxoeuF8Dj2oT1GHEnu49U5mJYkdeC8BAX2o");
    pub const MANIFEST: Pubkey =
        Pubkey::from_str_const("MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms");

    // Aggregators and routers.
    pub const JUPITER_V6: Pubkey =
        Pubkey::from_str_const("JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4");
    pub const JUPITER_V4: Pubkey =
        Pubkey::from_str_const("JUP4Fb2cqiRUcaTHdrPC8h2gNsA2ETXiPDD33WcGuJB");
    pub const OKX_DEX_ROUTER: Pubkey =
        Pubkey::from_str_const("proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u");
    pub const TITAN: Pubkey = Pubkey::from_str_const("T1TANpTeScyeqVzzgNViGDNrkQ6qHz9KrSBS4aNXvGT");
    pub const DFLOW: Pubkey =
        Pubkey::from_str_const("DF1ow4tspfHX9JwWJsAb9epbkA8hmpSEAtxXy1V27QBH");
    pub const HASHFLOW: Pubkey =
        Pubkey::from_str_const("CRhtqXk98ATqo1R8gLg7qcpEMuvoPzqD5GNicPPqLMD");
    pub const ONESOL: Pubkey =
        Pubkey::from_str_const("1SoLTvbiicqXZ3MJmnTL2WYXKLYpuxwHpa4yYrVQaMZ");
    /// Axiom Trade's router.
    pub const AXIOM: Pubkey =
        Pubkey::from_str_const("FLASHX8DrLbgeR8FcfNV1F5krxYcYMUdBkrP1EPBtxB9");
}

/// The SPL token programs.
pub mod token_program {
    use solana_pubkey::Pubkey;

    pub const SPL_TOKEN: Pubkey =
        Pubkey::from_str_const("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
    pub const SPL_TOKEN_2022: Pubkey =
        Pubkey::from_str_const("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");
}

/// The base mints an arbitrage cycle settles its profit in.
pub mod mint {
    use solana_pubkey::Pubkey;

    pub const WSOL: Pubkey = Pubkey::from_str_const("So11111111111111111111111111111111111111112");
    pub const USDC: Pubkey = Pubkey::from_str_const("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
    pub const USDT: Pubkey = Pubkey::from_str_const("Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB");
    pub const USD1: Pubkey = Pubkey::from_str_const("USD1ttGY1N17NEEHLmELoaybftRBUSErhqYiQzvEmuB");
    pub const USDS: Pubkey = Pubkey::from_str_const("USDSwr9ApdHk5bvJKMjzff41FfuX8bSxdKcR81vTwcA");

    /// Base mints in priority order: wSOL, then the dollar pegs.
    pub const BASE_MINTS: [Pubkey; 5] = [WSOL, USDC, USDT, USD1, USDS];

    /// True when `mint` is one of the base denominations a round trip settles in.
    pub fn is_base_mint(mint: &Pubkey) -> bool {
        BASE_MINTS.contains(mint)
    }
}
