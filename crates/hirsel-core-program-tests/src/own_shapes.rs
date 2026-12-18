use crate::cases::run_source_case;
use std::path::PathBuf;

pub(crate) const SMOKE_SEEDS: std::ops::Range<u64> = 0..24;

struct Generated {
    source: String,
    keys: Vec<String>,
    reaches_4407: bool,
}

fn generator() -> impl Fn(u64) -> Generated {
    let (program, functions) = crate::SourceProgram::lower(include_str!("own_shapes.hirsel"), None);
    let entry = functions["generate"];
    move |seed| {
        let run = hirsel_core_eval::run(&program, entry, &[seed, 0], u64::MAX);
        let text = String::from_utf8(run.stdout).unwrap();
        assert_eq!(
            run.outcome,
            hirsel_core_eval::Outcome::Returned(vec![0]),
            "seed {seed}: {text}"
        );
        let [source, keys, reach] = text.split_terminator('\0').collect::<Vec<_>>()[..] else {
            panic!("seed {seed}: {text}")
        };
        Generated {
            source: source.into(),
            keys: keys.lines().map(String::from).collect(),
            reaches_4407: reach == "1",
        }
    }
}

fn check(seeds: std::ops::Range<u64>) {
    let generate = generator();
    let mut report = vec![];
    let mut keys = std::collections::BTreeSet::new();
    let mut reach_4407 = vec![];
    for seed in seeds.clone() {
        let program = generate(seed);
        keys.extend(program.keys);
        if program.reaches_4407 {
            reach_4407.push(seed);
        }
        let path = PathBuf::from(format!("own-gen/seed-{seed}.hirsel"));
        let source = program.source.clone();
        let failures =
            std::panic::catch_unwind(|| run_source_case(&path, source)).unwrap_or_else(|fault| {
                vec![
                    fault
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| fault.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "non-string fault".into()),
                ]
            });
        if !failures.is_empty() {
            report.push(format!(
                "seed {seed}:\n  {}\n{}",
                failures.join("\n  "),
                program.source
            ));
        }
    }
    eprintln!(
        "own shapes: seeds {seeds:?}, {} (init, bare, into, control, sink, failure) keys, 4407 shape on {} seeds, first {:?}",
        keys.len(),
        reach_4407.len(),
        &reach_4407[..reach_4407.len().min(8)]
    );
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

#[test]
fn own_shapes_smoke() {
    let read = |name: &str| std::env::var(name).ok().map(|v| v.parse::<u64>().unwrap());
    match read("HIRSEL_OWN_SHAPE_SEEDS") {
        None => check(SMOKE_SEEDS),
        Some(count) => {
            let first = read("HIRSEL_OWN_SHAPE_FIRST").unwrap_or(SMOKE_SEEDS.end);
            check(first..first + count)
        }
    }
}
