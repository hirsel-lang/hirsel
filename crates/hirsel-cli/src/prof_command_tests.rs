use std::path::Path;

use hirsel_cli_args::{Action, Invocation, ProfileQueryOption, parse};
use hirsel_core_ids::prof_job::Mode;

use super::{
    MAX_PANIC_LOG_BYTES, Run, attach, raw_observation_dir, raw_observation_file,
    read_bounded_panic_log, stage_bounded_panic_log,
};

fn invoke(args: &[&str]) -> Invocation {
    let Action::Invoke(invocation) = parse(args.iter().map(|arg| (*arg).to_owned()))
        .unwrap_or_else(|error| panic!("parse {args:?}: {error}"))
    else {
        panic!("expected an invocation for {args:?}");
    };
    invocation
}

fn read_run(args: &[&str]) -> Result<Run, String> {
    let Invocation::Compiler(mut request) = invoke(args) else {
        panic!("expected a compiler request for {args:?}");
    };
    Run::read(&mut request).map_err(|error| error.to_string())
}

#[test]
fn rolling_capture_refuses_everything_it_cannot_record() {
    const ROLLING: &str = "host.prof.recorder_bytes=1048576";
    for (args, expected) in [
        (&["prof", "run", "--set", ROLLING][..], "requires --tasks"),
        (
            &[
                "prof",
                "run",
                "--tasks",
                "--set",
                "host.prof.snapshot_after_ns=5",
            ],
            "host.prof.snapshot_after_ns requires host.prof.recorder_bytes",
        ),
        (
            &[
                "prof",
                "run",
                "--tasks",
                "--set",
                "host.prof.recorder_bytes=1048575",
            ],
            "expected 1048576 through",
        ),
        (
            &[
                "prof",
                "run",
                "--tasks",
                "--set",
                "host.prof.recorder_bytes=9223372036854775808",
            ],
            "expected 1048576 through 9223372036854775807",
        ),
        (
            &[
                "prof",
                "run",
                "--tasks",
                "--set",
                ROLLING,
                "--set",
                "host.prof.snapshot_after_ns=0",
            ],
            "expected 1 through",
        ),
        (
            &["prof", "run", "--tasks", "--mem", "--set", ROLLING],
            "--mem",
        ),
        (
            &["prof", "run", "--tasks", "--kernel", "--set", ROLLING],
            "--kernel",
        ),
        (
            &[
                "prof", "run", "--tasks", "--pmu", "cycles", "--set", ROLLING,
            ],
            "--pmu",
        ),
        (
            &[
                "prof",
                "run",
                "--tasks",
                "--set",
                ROLLING,
                "--set",
                "host.prof.stack_bytes=4096",
            ],
            "host.prof.stack_bytes is unavailable",
        ),
        (
            &[
                "prof", "replay", "--tape", "t.htape", "--tasks", "--set", ROLLING,
            ],
            "prof replay",
        ),
    ] {
        let error = read_run(args)
            .err()
            .unwrap_or_else(|| panic!("accepted {args:?}"));
        assert!(error.contains(expected), "{args:?}: {error}");
    }
    let Invocation::Attach(request) = invoke(&["prof", "attach", "1", "--set", ROLLING]) else {
        panic!("expected an attach request");
    };
    let error = attach(request).unwrap_err().to_string();
    assert!(error.contains("prof attach"), "{error}");

    let run = read_run(&[
        "prof",
        "run",
        "--tasks",
        "--set",
        ROLLING,
        "--set",
        "host.prof.snapshot_after_ns=250000000",
    ])
    .unwrap();
    let Mode::Rolling(rolling) = run.mode() else {
        panic!("expected a rolling capture");
    };
    assert_eq!(run.sampling.job().freq, 0);
    let sampled = read_run(&[
        "prof",
        "run",
        "--tasks",
        "--set",
        ROLLING,
        "--set",
        "host.prof.cpu_hz=99",
    ])
    .unwrap();
    assert_eq!(sampled.sampling.job().freq, 99);
    assert_eq!(rolling.recorder_bytes, 1_048_576);
    assert_eq!(rolling.snapshot_after_ns, Some(250_000_000));
    assert!(matches!(
        read_run(&["prof", "run", "--tasks"]).unwrap().mode(),
        Mode::Run
    ));
}

#[test]
fn prof_query_subcommands_parse_limit_and_json() {
    for subcommand in ["stages", "units", "losses", "timeline"] {
        let args = vec![
            "prof".to_owned(),
            subcommand.to_owned(),
            "run.hprof".to_owned(),
            "--limit".to_owned(),
            "42".to_owned(),
            "--json".to_owned(),
        ];
        let Action::Invoke(Invocation::ProfileQuery(req)) =
            parse(args).expect("parse prof subcommand")
        else {
            panic!("expected ProfileQuery for prof {subcommand}");
        };
        assert_eq!(req.command.name, format!("prof {subcommand}"));
        assert_eq!(req.positional.as_deref(), Some("run.hprof"));
        assert!(req.options.contains(&ProfileQueryOption::Json));
        assert!(
            req.options
                .contains(&ProfileQueryOption::ProfRows("42".to_owned()))
        );
    }
}

#[test]
fn raw_observation_dir_uses_output_parent_instead_of_system_temp() {
    assert_eq!(
        raw_observation_dir(Path::new("profile.hprof")),
        Path::new(".")
    );
    assert_eq!(
        raw_observation_dir(Path::new("captures/profile.hprof")),
        Path::new("captures")
    );
    assert_eq!(
        raw_observation_dir(Path::new("/var/data/captures/profile.hprof")),
        Path::new("/var/data/captures")
    );
}

#[test]
fn raw_observation_file_stages_in_output_dir_and_cleans_up_on_drop() {
    let root = tempfile::tempdir().expect("tempdir");
    let output_dir = root.path().join("captures");
    std::fs::create_dir(&output_dir).expect("create output dir");
    let output_path = output_dir.join("profile.hprof");

    let raw = raw_observation_file(&output_path).expect("stage raw observation file");
    let staged_path = raw.path().to_path_buf();
    assert_eq!(staged_path.parent(), Some(output_dir.as_path()));
    assert_ne!(staged_path.parent(), Some(std::env::temp_dir().as_path()));
    assert!(staged_path.exists());

    drop(raw);
    assert!(!staged_path.exists());
}

#[test]
fn prof_export_requires_pprof_format_and_output_path() {
    for (args, expected) in [
        (
            &["prof", "export", "run.hprof", "--out", "out.pb"][..],
            "prof export requires --format pprof",
        ),
        (
            &[
                "prof",
                "export",
                "run.hprof",
                "--format",
                "json",
                "--out",
                "out.pb",
            ],
            "prof export requires --format pprof",
        ),
        (
            &["prof", "export", "run.hprof", "--format", "pprof"],
            "prof export requires --out PATH",
        ),
    ] {
        let Invocation::ProfileExport(request) = invoke(args) else {
            panic!("expected ProfileExport for {args:?}");
        };
        let error = super::export(request).unwrap_err().to_string();
        assert!(error.contains(expected), "{args:?}: {error}");
    }
}

#[test]
fn panic_log_reader_enforces_size_utf8_and_nul_bounds() {
    let dir = tempfile::tempdir().expect("tempdir");

    let exact = dir.path().join("exact.log");
    let exact_bytes = vec![b'a'; MAX_PANIC_LOG_BYTES as usize];
    std::fs::write(&exact, &exact_bytes).expect("write exact log");
    assert_eq!(
        read_bounded_panic_log(&exact)
            .expect("64 KiB log fits")
            .len(),
        MAX_PANIC_LOG_BYTES as usize
    );
    let mut staged = stage_bounded_panic_log(&exact).expect("stage 64 KiB log");
    let mut rewound = Vec::new();
    std::io::Read::read_to_end(&mut staged, &mut rewound).expect("read rewound snapshot");
    assert_eq!(rewound, exact_bytes);

    let too_big = dir.path().join("oversized.log");
    std::fs::write(&too_big, vec![b'a'; MAX_PANIC_LOG_BYTES as usize + 1])
        .expect("write oversized log");
    let err = read_bounded_panic_log(&too_big).expect_err("oversized log refused");
    assert!(
        err.to_string().contains(&format!(
            "exceeds {MAX_PANIC_LOG_BYTES} bytes (65537 bytes)"
        )),
        "{err}"
    );

    let nul = dir.path().join("nul.log");
    std::fs::write(&nul, b"stack backtrace:\0").expect("write nul log");
    let err = read_bounded_panic_log(&nul).expect_err("NUL log refused");
    assert!(err.to_string().contains("NUL byte"), "{err}");

    let bad_utf8 = dir.path().join("bad-utf8.log");
    std::fs::write(&bad_utf8, [0xff, 0xfe]).expect("write invalid utf8");
    let err = read_bounded_panic_log(&bad_utf8).expect_err("invalid UTF-8 refused");
    assert!(err.to_string().contains("valid UTF-8"), "{err}");
}
