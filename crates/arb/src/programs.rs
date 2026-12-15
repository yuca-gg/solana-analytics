//! DEX aggregators and routers: the public entry programs a trade is routed through. A router is
//! never a pool, so its own instruction is not a swap leg; the venue legs it CPIs are.

use crate::constants::program;
use solana_pubkey::Pubkey;

/// A DEX aggregator / swap router.
pub struct Aggregator {
    /// Program id.
    pub program: Pubkey,
    /// Stable kebab-case identifier, one per program.
    pub label: &'static str,
    /// Display name of the brand. Program versions of one brand share it.
    pub name: &'static str,
}

/// The known aggregators / routers.
pub const AGGREGATORS: [Aggregator; 8] = [
    Aggregator {
        program: program::JUPITER_V6,
        label: "jupiter-v6",
        name: "Jupiter",
    },
    Aggregator {
        program: program::JUPITER_V4,
        label: "jupiter-v4",
        name: "Jupiter",
    },
    Aggregator {
        program: program::OKX_DEX_ROUTER,
        label: "okx-dex-router",
        name: "OKX DEX",
    },
    Aggregator {
        program: program::TITAN,
        label: "titan",
        name: "Titan",
    },
    Aggregator {
        program: program::DFLOW,
        label: "dflow",
        name: "DFlow",
    },
    Aggregator {
        program: program::HASHFLOW,
        label: "hashflow",
        name: "Hashflow",
    },
    Aggregator {
        program: program::ONESOL,
        label: "1sol",
        name: "1Sol",
    },
    // Axiom Trade's public swap program: it routes user orderflow through real pools, so its hops are
    // legs of those pools and it is never a venue of its own.
    Aggregator {
        program: program::AXIOM,
        label: "axiom",
        name: "Axiom Trade",
    },
];

/// The program ids of [`AGGREGATORS`], in the same order.
pub const AGGREGATOR_PROGRAMS: [Pubkey; AGGREGATORS.len()] = {
    let mut out = [Pubkey::new_from_array([0; 32]); AGGREGATORS.len()];
    let mut i = 0;
    while i < AGGREGATORS.len() {
        out[i] = AGGREGATORS[i].program;
        i += 1;
    }
    out
};

/// The aggregator entry for `id`, if it is a known router.
pub fn aggregator(id: &Pubkey) -> Option<&'static Aggregator> {
    AGGREGATORS.iter().find(|a| a.program == *id)
}

/// True if `id` is a known DEX aggregator / router.
pub fn is_aggregator(id: &Pubkey) -> bool {
    AGGREGATOR_PROGRAMS.contains(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregators_are_recognized_and_never_venues() {
        for a in &AGGREGATORS {
            assert!(is_aggregator(&a.program), "{} is an aggregator", a.label);
            assert_eq!(aggregator(&a.program).map(|x| x.label), Some(a.label));
            assert!(!crate::dex::is_dex(&a.program), "{} is not a DEX", a.label);
        }
        assert!(!is_aggregator(&program::RAYDIUM_AMM_V4));
    }
}
