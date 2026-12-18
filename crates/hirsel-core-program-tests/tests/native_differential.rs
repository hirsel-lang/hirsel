#![allow(dead_code)]
const NATIVE: hirsel_core_layout::Target = hirsel_core_layout::Target::X86_64Linux;
hirsel_guard::install!();
include!("../../hirsel-cranelift/tests/support/native.rs");

use hirsel_core_program_tests::{SourceProgram, combine, differential};

#[derive(Clone, Copy, Debug)]
enum Backend {
    Cranelift,
    Llvm,
}

struct Engine<'a> {
    program: &'a SourceProgram,
    backend: Backend,
}

impl NativeInput for Engine<'_> {
    fn module(&self) -> &c::Module {
        self.program
    }
    fn object(&self, optimize: bool, debug: bool, observing: bool) -> Vec<u8> {
        match self.backend {
            Backend::Cranelift => {
                self.program
                    .cranelift_object(NATIVE_TARGET, optimize, debug, observing)
            }
            Backend::Llvm => {
                let objects = self
                    .program
                    .llvm_texts(NATIVE, observing, debug)
                    .iter()
                    .map(|ir| {
                        verify_ir(ir);
                        hirsel_llvm_lazy::compile_ir_for_target(ir, optimize, NATIVE).unwrap()
                    })
                    .collect::<Vec<_>>();
                combine(&objects, NATIVE)
            }
        }
    }
    fn sites(&self) -> Vec<u64> {
        self.program.sites.clone()
    }
}

include!("support/cores.rs");

fn verify_ir(ir: &str) {
    use llvm_sys::{
        analysis::{LLVMVerifierFailureAction, LLVMVerifyModule},
        core::*,
        ir_reader::LLVMParseIRInContext2,
    };
    use std::{ffi::CStr, ptr};
    // SAFETY: all LLVM objects are owned in this scope; parse consumes the copied buffer.
    unsafe {
        let context = LLVMContextCreate();
        let buffer = LLVMCreateMemoryBufferWithMemoryRangeCopy(
            ir.as_ptr().cast(),
            ir.len(),
            c"differential".as_ptr(),
        );
        let mut module = ptr::null_mut();
        let mut error = ptr::null_mut();
        let parsed = LLVMParseIRInContext2(context, buffer, &mut module, &mut error);
        let valid = parsed == 0
            && LLVMVerifyModule(
                module,
                LLVMVerifierFailureAction::LLVMReturnStatusAction,
                &mut error,
            ) == 0;
        let message = if error.is_null() {
            String::new()
        } else {
            let s = CStr::from_ptr(error).to_string_lossy().into_owned();
            LLVMDisposeMessage(error);
            s
        };
        if !module.is_null() {
            LLVMDisposeModule(module);
        }
        LLVMContextDispose(context);
        assert!(valid, "LLVM verifier: {message}\n{ir}");
    }
}

fn lower(
    generated: differential::Program,
) -> (
    differential::Program,
    SourceProgram,
    Vec<(FuncId, Vec<u64>)>,
) {
    let seed = generated.seed;
    let (program, names) = SourceProgram::lower(&generated.source, None);
    wf::module(&program).unwrap_or_else(|e| {
        panic!(
            "seed {seed}: generated module is not well formed: {e}\n{}",
            generated.source
        )
    });
    let runs = generated
        .runs
        .iter()
        .map(|(name, args)| {
            let f = *names
                .get(name)
                .unwrap_or_else(|| panic!("seed {seed}: no entry {name}"));
            let signature = &program.signatures[program.functions[f.index()].signature.index()];
            let words = signature
                .params
                .iter()
                .zip(args)
                .map(|(p, a)| {
                    let Param::Value(t) = p else {
                        panic!("seed {seed}: {name} takes a scalar")
                    };
                    eval::scalar(*t, a)
                })
                .collect();
            (f, words)
        })
        .collect();
    (generated, program, runs)
}

struct ContractEval {
    _child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

impl ContractEval {
    fn start() -> Self {
        use std::process::Stdio;
        let binary = hirsel_core_program_tests::repo()
            .join(std::env::var_os("HIRSEL_CONTRACT_EVAL").expect("HIRSEL_CONTRACT_EVAL"));
        let mut child = Command::new(binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("contract evaluator");
        Self {
            stdin: child.stdin.take().unwrap(),
            stdout: std::io::BufReader::new(child.stdout.take().unwrap()),
            _child: child,
        }
    }
    fn ask(&mut self, request: &serde_json::Value) -> serde_json::Value {
        use std::io::{BufRead, Write};
        writeln!(self.stdin, "{request}").expect("contract evaluator request");
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .expect("contract evaluator report");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("contract evaluator: {e}: {line}"))
    }
}

fn contract_agrees(contract: &mut ContractEval, generated: &differential::Program) {
    let closed = generated.closed();
    let (program, names) = SourceProgram::lower(&closed, None);
    let files = tempfile::tempdir().unwrap();
    let main = files.path().join("main.hirsel");
    fs::write(&main, &closed).unwrap();
    let manifest = files.path().join("inputs.json");
    let core = hirsel_core_program_tests::repo().join("core/core");
    let inputs = hirsel_core_program_tests::source_manifest(&closed, main, &core, "main");
    fs::write(&manifest, serde_json::to_vec(&inputs).unwrap()).unwrap();
    for k in 0..generated.runs.len() {
        let name = format!("closed{k}");
        let f = names[&name];
        let signature = &program.signatures[program.functions[f.index()].signature.index()];
        let (report, _) = eval::run_entry_with_grants(
            std::borrow::Cow::Borrowed(&program),
            f,
            &[],
            u64::MAX,
            eval::Nans::Scrambled,
            None,
            1_000_000_000,
            &eval::Revisions::new(),
            eval::EntryObservations {
                events: false,
                cleanup_trace: false,
            },
            &program.sites,
            None,
            None,
            None,
            Default::default(),
        );
        let outcome = match report.outcome {
            Outcome::Returned(values) => serde_json::json!({"kind":"returned", "values":
                signature.results.iter().zip(values).map(|(&t, x)| eval::observed(t.ty(), x)).collect::<Vec<_>>()}),
            Outcome::Failed(causes) => serde_json::json!({"kind":"failed", "causes":causes}),
            Outcome::Stopped(name) => serde_json::json!({"kind":"stopped", "name":name}),
        };
        let expected = serde_json::json!({"outcome":outcome, "used":report.used,
            "stdout":report.stdout, "stderr":report.stderr,
            "sited":report.sites.iter().map(Option::is_some).collect::<Vec<_>>()});
        let answer = contract.ask(&serde_json::json!({
            "manifest": manifest.to_str().unwrap(),
            "entry": format!("app@1/main/{name}"),
        }));
        let actual = serde_json::json!({"outcome":answer["outcome"], "used":answer["used"],
            "stdout":answer["stdout"], "stderr":answer["stderr"],
            "sited":answer["cause_sites"].as_array().map(|s| s.iter().map(|x| !x.is_null()).collect::<Vec<_>>())});
        assert_eq!(actual, expected, "{name}: contract evaluator {answer}");
    }
}

fn agree(seeds: std::ops::Range<u64>) {
    let mut failures = Vec::new();
    let mut count = 0;
    let mut contract = ContractEval::start();
    let mut tally = std::collections::BTreeMap::<String, usize>::new();
    for generated in differential::generate(seeds) {
        let seed = generated.seed;
        let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lower(generated)));
        let (generated, program, runs) = match attempt {
            Ok(lowered) => lowered,
            Err(error) => {
                failures.push(format!("seed {seed}: generator: {}", panic_text(&error)));
                continue;
            }
        };
        count += runs.len();
        let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            contract_agrees(&mut contract, &generated)
        }));
        if let Err(error) = attempt {
            failures.push(format!(
                "seed {seed} contract evaluator: {}\n{}",
                panic_text(&error),
                generated.closed()
            ));
        }
        let mut outcomes = Vec::new();
        for (f, args) in &runs {
            let report = eval::run_injected(&program, *f, args, 1_000_000, None);
            let kind = match &report.outcome {
                Outcome::Returned(_) => "returned".to_string(),
                Outcome::Failed(causes) => causes.join(","),
                Outcome::Stopped(_) => "stopped".to_string(),
            };
            *tally.entry(kind).or_default() += 1;
            if !report.trace.is_empty() {
                *tally.entry("drop trace".into()).or_default() += 1;
            }
            outcomes.push(report.outcome);
        }
        failures.extend(generated.unmet(|k| &outcomes[k]));
        for backend in [Backend::Cranelift, Backend::Llvm] {
            let engine = Engine {
                program: &program,
                backend,
            };
            for optimize in [false, true] {
                let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    execute_reports_checked(
                        &engine,
                        &runs,
                        optimize,
                        1_000_000,
                        None,
                        None,
                        NativeCheck::Differential,
                    )
                }));
                if let Err(error) = attempt {
                    failures.push(format!(
                        "seed {seed} {backend:?} {}: {}\n{}",
                        if optimize { "release" } else { "dev" },
                        panic_text(&error),
                        generated.source
                    ));
                }
            }
        }
    }
    println!("native differential runs: {count}; evaluator outcomes: {tally:?}");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn panic_text(error: &Box<dyn std::any::Any + Send>) -> String {
    error
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| error.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "non-string panic".into())
}

#[test]
fn native_differential_smoke() {
    let read = |name: &str| std::env::var(name).ok().map(|v| v.parse::<u64>().unwrap());
    match read("HIRSEL_DIFFERENTIAL_SEEDS") {
        None => agree(differential::SMOKE_SEEDS),
        Some(count) => {
            assert!(
                count > 0,
                "HIRSEL_DIFFERENTIAL_SEEDS=0 requests no seeds; a campaign needs at least one"
            );
            let first = read("HIRSEL_DIFFERENTIAL_FIRST").unwrap_or(differential::SMOKE_SEEDS.end);
            agree(first..first + count)
        }
    }
}

#[test]
fn sealed_builders_publish_and_refund_to_the_original_payer() {
    let source = r#"
@compact(u16)
type Note { body: Text }

fn handoff[in r](take b: Builder[Note, in r]) -> Note in r {
    finish_trim(take b)
}

fn destination() -> u64 {
    match (bound bytes 64 {
        region r {
            let made = build_in(
                r, bytes 64,
                fn(mut d: Dest[Note]) -> Result[Child[Note], BuildError] {
                    dest.put(mut d, Note(body: "hi"))
                },
            )
            match made {
                Ok(take b) => match (bound bytes 0 { handoff(take b) }) {
                    Ok(note) => {
                        let after = text.copy_in(r, "123456789012345678901234567890123456789012345678")
                        text.len(note.body) * 100 + text.len(after)
                    },
                    Error(_) => 901,
                },
                Error(_) => 902,
            }
        }
    }) {
        Ok(v) => v,
        Error(_) => 903,
    }
}

fn streaming() -> u64 {
    match (bound bytes 64 {
        region r {
            let made = build_stream_in(
                r, bytes 64,
                fn(take w: Writer[Note, in r]) -> Result[Child[Note], BuildError] {
                    emit(take w, Note(body: "bye"))
                },
            )
            match made {
                Ok(take b) => match (bound bytes 0 { handoff(take b) }) {
                    Ok(note) => {
                        let after = text.copy_in(r, "123456789012345678901234567890123456789012345678")
                        text.len(note.body) * 100 + text.len(after)
                    },
                    Error(_) => 901,
                },
                Error(_) => 902,
            }
        }
    }) {
        Ok(v) => v,
        Error(_) => 903,
    }
}
"#;
    let (program, names) = SourceProgram::lower(source, None);
    wf::module(&program).unwrap();
    let runs = [(names["destination"], vec![]), (names["streaming"], vec![])];
    let reports: Vec<_> = runs
        .iter()
        .zip([248, 348])
        .map(|((f, args), expected)| {
            let report = eval::run(&program, *f, args, 64);
            assert_eq!(report.outcome, Outcome::Returned(vec![expected]));
            assert_eq!(report.used, 0);
            report
        })
        .collect();
    for backend in [Backend::Cranelift, Backend::Llvm] {
        let engine = Engine {
            program: &program,
            backend,
        };
        execute_reports_checked(
            &engine,
            &runs,
            false,
            64,
            None,
            Some(&reports),
            NativeCheck::Exact,
        );
    }
}

#[path = "support/spans.rs"]
mod spans;
include!("support/span_native.rs");

include!("support/llvm_body.rs");
include!("support/move_prefix.rs");
