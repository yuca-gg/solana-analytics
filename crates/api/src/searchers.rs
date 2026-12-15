//! The largest searchers with what they trade, and the programs they run (`/searchers`).

use clickhouse::{Row, error::Error};
use serde::{Deserialize, Serialize};

use crate::{
    analytics::{ArbScope, LONG_TAIL_ARBS, SearcherRow, TopSearcher},
    state::{pct, round2},
    store::{BACKGROUND_QUERY_SECS, Store, timed},
};

/// What a searcher's arb value is split by, with the name of one part.
#[derive(Debug, Row, Deserialize)]
struct PartRow {
    fee_payer: String,
    name: String,
    usd: f64,
}

/// The searchers' largest tokens, DEXes and programs, each searcher's in descending order.
pub(crate) struct Parts {
    tokens: Vec<PartRow>,
    dexes: Vec<PartRow>,
    programs: Vec<PartRow>,
}

/// The arbs that ran one program; `program` is empty for those with none recorded.
#[derive(Debug, Row, Deserialize)]
pub(crate) struct ProgramRow {
    program: String,
    arbs: u64,
    usd: f64,
    backrun_usd: f64,
    cost_usd: f64,
    searchers: u64,
    /// How many programs the window has.
    programs: u64,
}

impl Store {
    /// The 50 programs with the most arb value, descending.
    pub(crate) async fn programs(&self, scope: ArbScope<'_>) -> Result<Vec<ProgramRow>, Error> {
        let sql = format!(
            "SELECT program, count() AS arbs, sum(usd) AS total, sumIf(usd, trigger_sig != ''),
                    sum((base_fee + priority_fee + jito_tip) / 1e9 * sol_price_usd),
                    uniqExact(fee_payer), countIf(program != '') OVER () AS programs
             FROM {LONG_TAIL_ARBS} GROUP BY program ORDER BY total DESC, program LIMIT 50"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("programs", scope.bind(q).fetch_all()).await
    }

    /// The three tokens, three DEXes and one program with the most value of each of `fee_payers`.
    pub(crate) async fn searcher_parts(
        &self,
        scope: ArbScope<'_>,
        fee_payers: &[&str],
    ) -> Result<Parts, Error> {
        let by = async |what, name, value, join, most: u64| {
            let sql = format!(
                "SELECT fee_payer, {name} AS name, sum({value}) AS total FROM {LONG_TAIL_ARBS} {join}
                 WHERE fee_payer IN ? GROUP BY fee_payer, name
                 ORDER BY total DESC, name LIMIT ? BY fee_payer"
            );
            let q = self.query(&sql, BACKGROUND_QUERY_SECS);
            timed(what, scope.bind(q).bind(fee_payers).bind(most).fetch_all()).await
        };
        let dex = "splitByChar('@', leg)[1]";
        let share = "usd / length(route)";
        let legs = "ARRAY JOIN route AS leg";
        Ok(Parts {
            tokens: by("searcher_tokens", "token", "usd", "", 3).await?,
            dexes: by("searcher_dexes", dex, share, legs, 3).await?,
            programs: by("searcher_programs", "program", "usd", "", 1).await?,
        })
    }
}

/// The contract's `SearcherListResponse`, less the window.
#[derive(Debug, Serialize)]
pub(crate) struct Searchers {
    searcher_count: u64,
    program_count: u64,
    searchers: Vec<Searcher>,
    programs: Vec<Program>,
}

#[derive(Debug, Serialize)]
struct Searcher {
    #[serde(flatten)]
    top: TopSearcher,
    tipped_arb_share: f64,
    token_count: u64,
    program: Option<String>,
    top_tokens: Vec<Token>,
    top_dexes: Vec<Dex>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Token {
    mint: String,
    arb_value_usd: f64,
}

#[derive(Debug, PartialEq, Serialize)]
struct Dex {
    dex: String,
    arb_value_usd: f64,
}

#[derive(Debug, Serialize)]
struct Program {
    program: Option<String>,
    arb_count: u64,
    arb_value_usd: f64,
    arb_value_share: f64,
    backrun_value_usd: f64,
    cost_usd: f64,
    searcher_count: u64,
}

/// `arbs.program` as served: empty when the arb ran no program of its own.
pub(crate) fn program_id(program: String) -> Option<String> {
    (!program.is_empty()).then_some(program)
}

/// `top` has `rows` as served, in the same order.
pub(crate) fn searcher_list(
    rows: &[SearcherRow],
    top: Vec<TopSearcher>,
    parts: &Parts,
    programs: Vec<ProgramRow>,
    total_usd: f64,
) -> Searchers {
    fn of<'a>(parts: &'a [PartRow], s: &'a SearcherRow) -> impl Iterator<Item = &'a PartRow> {
        parts.iter().filter(|p| p.fee_payer == s.fee_payer)
    }
    Searchers {
        searcher_count: rows.first().map_or(0, |s| s.searchers),
        program_count: programs.first().map_or(0, |p| p.programs),
        searchers: rows
            .iter()
            .zip(top)
            .map(|(s, top)| Searcher {
                top,
                tipped_arb_share: pct(s.tipped as f64, s.arbs as f64),
                token_count: s.tokens,
                program: of(&parts.programs, s)
                    .next()
                    .and_then(|p| program_id(p.name.clone())),
                top_tokens: of(&parts.tokens, s)
                    .map(|p| Token {
                        mint: p.name.clone(),
                        arb_value_usd: round2(p.usd),
                    })
                    .collect(),
                top_dexes: of(&parts.dexes, s)
                    .map(|p| Dex {
                        dex: p.name.clone(),
                        arb_value_usd: round2(p.usd),
                    })
                    .collect(),
            })
            .collect(),
        programs: programs
            .into_iter()
            .map(|p| Program {
                program: program_id(p.program),
                arb_count: p.arbs,
                arb_value_usd: round2(p.usd),
                arb_value_share: pct(p.usd, total_usd),
                backrun_value_usd: round2(p.backrun_usd),
                cost_usd: round2(p.cost_usd),
                searcher_count: p.searchers,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::{tests::searcher, top_searchers};

    #[test]
    fn each_searcher_gets_its_own_parts_and_no_program_is_null() {
        let part = |fee_payer: &str, name: &str, usd| PartRow {
            fee_payer: fee_payer.into(),
            name: name.into(),
            usd,
        };
        let rows = [
            SearcherRow {
                arbs: 3,
                tipped: 1,
                ..searcher("Aaa", 60.0)
            },
            searcher("Bbb", 40.0),
        ];
        let parts = Parts {
            tokens: vec![
                part("Aaa", "T1", 50.0),
                part("Bbb", "T1", 40.0),
                part("Aaa", "T2", 10.0),
            ],
            dexes: vec![part("Aaa", "pumpswap", 30.004)],
            programs: vec![part("Aaa", "P", 60.0), part("Bbb", "", 40.0)],
        };
        let program = |program: &str, usd| ProgramRow {
            program: program.into(),
            arbs: 1,
            usd,
            backrun_usd: 0.0,
            cost_usd: 0.0,
            searchers: 1,
            programs: 1,
        };
        let top = top_searchers(&rows, &[], 100.0);
        let s = searcher_list(
            &rows,
            top,
            &parts,
            vec![program("P", 60.0), program("", 40.0)],
            100.0,
        );
        assert_eq!((s.searcher_count, s.program_count), (7, 1));
        let (a, b) = (&s.searchers[0], &s.searchers[1]);
        assert_eq!(
            (a.tipped_arb_share, a.program.as_deref()),
            (33.33, Some("P"))
        );
        let mints: Vec<&str> = a.top_tokens.iter().map(|t| t.mint.as_str()).collect();
        assert_eq!(mints, ["T1", "T2"]);
        assert_eq!(a.top_dexes[0].arb_value_usd, 30.0);
        assert_eq!((b.program.as_deref(), b.top_dexes.len()), (None, 0));
        assert_eq!(s.programs[1].program, None);
        assert_eq!(s.programs[1].arb_value_share, 40.0);
        let json = serde_json::to_value(a).expect("json");
        assert_eq!(
            (&json["address"], &json["arb_value_share"]),
            (&"Aaa".into(), &60.0.into())
        );
    }
}
