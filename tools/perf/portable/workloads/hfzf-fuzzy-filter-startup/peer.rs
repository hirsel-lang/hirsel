//! In-memory skim match and stable ranking adapter.
use skim::prelude::{CaseMatching, FuzzyEngine, MatchEngine, MatchResult, Typos};
use std::cmp::Reverse;
use std::io::{self, Read, Write};

type Row = (&'static str, MatchResult);

fn rank(text: &'static str, query: &str, case: CaseMatching, limit: usize) -> Vec<Row> {
    let engine = FuzzyEngine::builder()
        .query(query)
        .case(case)
        .typos(Typos::Disabled)
        .build();
    let mut rows: Vec<_> = text
        .lines()
        .filter_map(|line| engine.match_item(&line).map(|result| (line, result)))
        .collect();
    rows.sort_by_key(|(_, result)| Reverse(result.rank.score));
    rows.truncate(limit);
    rows
}

fn signal(message: &str, expected: u8) {
    println!("{message}");
    io::stdout().flush().unwrap();
    let mut byte = [0];
    io::stdin().read_exact(&mut byte).unwrap();
    assert_eq!(byte[0], expected);
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let case = match args.next().as_deref() {
        Some("ignore") => CaseMatching::Ignore,
        Some("respect") => CaseMatching::Respect,
        _ => panic!("expected ignore or respect"),
    };
    // SkimItem requires 'static. One corpus lives for this process's entire run.
    let text: &'static str = std::fs::read_to_string("inputs/warm")?.leak();
    let batches = if let Some(query) = args.next() {
        vec![rank(text, &query, case, usize::MAX)]
    } else {
        let queries = std::fs::read_to_string("inputs/queries")?;
        signal("ready", b'!');
        let batches = queries.lines().map(|q| rank(text, q, case, 8)).collect();
        signal("done", b'?');
        batches
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    for rows in batches {
        for (line, result) in rows {
            writeln!(out, "{}\t{line}", result.rank.score)?;
        }
        writeln!(out)?;
    }
    out.flush()
}
