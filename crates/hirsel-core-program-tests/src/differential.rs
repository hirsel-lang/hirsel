use hirsel_core_eval::Outcome;

pub const SMOKE_SEEDS: std::ops::Range<u64> = 0..24;

pub struct Program {
    pub seed: u64,
    pub source: String,
    pub runs: Vec<(String, Vec<String>)>,
    pub stack_runs: Vec<(String, Vec<String>)>,
    pub expected: Vec<(usize, Expected)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expected {
    Returns(u64),
    Fails(String),
}

macro_rules! source_laws {
    ($($file:literal),*) => {
        [$(($file, include_str!(concat!("../../../compiler/hirsel-source-laws/", $file)))),*]
    };
}

const SOURCE_LAWS: [(&str, &str); 10] = source_laws!(
    "hirsel.hcfg",
    "floats.hirsel",
    "choices.hirsel",
    "draws.hirsel",
    "expect.hirsel",
    "rows.hirsel",
    "render.hirsel",
    "judge.hirsel",
    "source_row.hirsel",
    "program.hirsel"
);

/// The programs of `seeds`, drawn by the checked source-law package in one
/// evaluator run.
pub fn generate(seeds: std::ops::Range<u64>) -> Vec<Program> {
    let files = tempfile::tempdir().unwrap();
    for (file, text) in SOURCE_LAWS {
        std::fs::write(files.path().join(file), text).unwrap();
    }
    let driver = format!(
        "// fixture: package source_laws {}\nfn programs(first: u64, count: u64, out: Stdout) -> u64 waits {{\n    source_laws.program.send(first, count, out)\n}}\n",
        files.path().display()
    );
    let (module, names) = crate::SourceProgram::lower(&driver, None);
    let count = seeds.end - seeds.start;
    let report = hirsel_core_eval::run(
        &module,
        names["programs"],
        &[seeds.start, count, 0],
        u64::MAX,
    );
    let text = String::from_utf8(report.stdout).unwrap();
    assert_eq!(
        report.outcome,
        Outcome::Returned(vec![0]),
        "source-law programs for seeds {seeds:?}: {text}"
    );
    let parts = text.split_terminator('\0').collect::<Vec<_>>();
    assert_eq!(parts.len() as u64, 4 * count, "seeds {seeds:?}");
    let calls = |lines: &str| {
        lines
            .lines()
            .map(|line| {
                let mut words = line.split(' ').map(str::to_owned);
                (words.next().unwrap(), words.collect())
            })
            .collect()
    };
    seeds
        .zip(parts.chunks(4))
        .map(|(seed, part)| Program {
            seed,
            source: part[0].into(),
            runs: calls(part[1]),
            stack_runs: calls(part[2]),
            expected: part[3]
                .lines()
                .map(|line| match line.split(' ').collect::<Vec<_>>()[..] {
                    [k, "returns", v] => {
                        (k.parse().unwrap(), Expected::Returns(v.parse().unwrap()))
                    }
                    [k, "fails", cause] => (k.parse().unwrap(), Expected::Fails(cause.into())),
                    _ => panic!("seed {seed}: outcome {line}"),
                })
                .collect(),
        })
        .collect()
}

impl Program {
    pub fn unmet<'a>(&self, outcome: impl Fn(usize) -> &'a Outcome) -> Vec<String> {
        self.expected
            .iter()
            .filter_map(|(k, expected)| {
                let k = *k;
                let actual = outcome(k);
                let met = match (expected, actual) {
                    (Expected::Returns(v), Outcome::Returned(values)) => values == &[*v],
                    (Expected::Fails(cause), Outcome::Failed(causes)) => {
                        causes.first().is_some_and(|c| c == cause)
                    }
                    _ => false,
                };
                let (name, args) = &self.runs[k];
                (!met).then(|| {
                    format!(
                        "seed {} run {k} {name}({}): generator expects {expected:?}, got {actual:?}",
                        self.seed,
                        args.join(", ")
                    )
                })
            })
            .collect()
    }

    pub fn closed(&self) -> String {
        let mut source = self.source.clone();
        for (k, (name, args)) in self.runs.iter().enumerate() {
            let signature = signature(&self.source, name)
                .unwrap_or_else(|| panic!("run entry {name} is a generated function"));
            let literals = signature
                .params
                .iter()
                .zip(args)
                .map(|(ty, arg)| typed_literal(ty, arg))
                .collect::<Vec<_>>()
                .join(", ");
            source.push_str(&format!(
                "fn closed{k}() -> {} {{\n    {name}({literals})\n}}\n\n",
                signature.result
            ));
        }
        source
    }
}

struct Signature {
    params: Vec<String>,
    result: String,
}

fn signature(source: &str, name: &str) -> Option<Signature> {
    let line = source
        .lines()
        .find(|l| l.starts_with(&format!("fn {name}(")))?;
    let (params, result) = line[format!("fn {name}(").len()..].split_once(") -> ")?;
    let params = params
        .split(", ")
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once(": ").unwrap().1.to_owned())
        .collect();
    Some(Signature {
        params,
        result: result.trim_end_matches(" {").to_owned(),
    })
}

fn typed_literal(ty: &str, arg: &str) -> String {
    match ty {
        "bool" => arg.into(),
        "f32" => format!(
            "float.from_bits32({}u32)",
            u32::from_str_radix(arg.trim_start_matches("0x"), 16).unwrap()
        ),
        "f64" => format!(
            "float.from_bits64({}u64)",
            u64::from_str_radix(arg.trim_start_matches("0x"), 16).unwrap()
        ),
        int => format!("{arg}{int}"),
    }
}

#[test]
fn unwrap_expectation_catches_a_shared_comparison_flip() {
    let seed = 5;
    let mut generated = generate(seed..seed + 1).remove(0);
    let shared = generated
        .source
        .replace("Option[u64] = if n > ", "Option[u64] = if n >= ");
    assert_ne!(
        shared, generated.source,
        "seed {seed} leads with Shape::Unwrap"
    );
    generated.source = shared;
    let (program, names) = crate::SourceProgram::lower(&generated.source, None);
    hirsel_core_ir::wf::module(&program).unwrap();
    let outcomes: std::collections::BTreeMap<usize, Outcome> = generated
        .expected
        .iter()
        .map(|&(k, _)| {
            let (name, args) = &generated.runs[k];
            let args: Vec<u64> = args.iter().map(|a| a.parse().unwrap()).collect();
            let report =
                hirsel_core_eval::run_injected(&program, names[name], &args, 1_000_000, None);
            (k, report.outcome)
        })
        .collect();
    let unmet = generated.unmet(|k| &outcomes[&k]);
    assert!(
        unmet
            .iter()
            .any(|m| m.starts_with(&format!("seed {seed} "))
                && m.contains("expects Fails(\"Unwrap\")")),
        "{unmet:?}"
    );
}
