use std::{fs, path::Path, process::Command};

use super::hirsel;

#[test]
fn panic_return_pc_resolves_the_inlined_call_site() {
    let dir = tempfile::tempdir().unwrap();
    let capture = |key| {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(std::env::var_os(key).unwrap())
            .canonicalize()
            .unwrap();
        let panic = Command::new(&fixture)
            .current_dir(dir.path())
            .env("RUST_BACKTRACE", "full")
            .output()
            .unwrap();
        assert!(!panic.status.success());
        fs::write(dir.path().join("panic.txt"), &panic.stderr).unwrap();
        (fixture, String::from_utf8(panic.stderr).unwrap())
    };
    let symbolize = |image: &Path| {
        hirsel_native_fixtures::process::tape_request(
            &[
                "prof".into(),
                "symbolize".into(),
                "panic.txt".into(),
                image.to_str().unwrap().into(),
            ],
            dir.path(),
        )
    };
    let matching = |key| {
        let (fixture, _) = capture(key);
        let (code, stdout, stderr) = symbolize(&fixture);
        assert_eq!(code, Some(0), "{stderr}");
        let sites: Vec<_> = stdout
            .lines()
            .filter_map(|row| {
                let (frame, location) = row.split_once(" at ")?;
                let name = frame.split_whitespace().last()?.rsplit("::").next()?;
                let (path, line) = location.rsplit_once(':')?;
                (Path::new(path).file_name()?.to_str()? == "panic_fixture.rs")
                    .then(|| (name, line.parse::<u32>().unwrap()))
            })
            .collect();
        assert_eq!(sites, [("panic_inline", 4), ("main", 10)], "{stdout}");
        fixture
    };
    matching("HIRSEL_PANIC_ORDINARY");
    let fixture = matching("HIRSEL_PANIC_FIXTURE");

    let cli = hirsel(&[], dir.path());
    let (code, _, stderr) = symbolize(Path::new(cli.get_program()));
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("panic build ID does not match the executable"),
        "{stderr}"
    );

    for key in ["HIRSEL_PANIC_NO_ID", "HIRSEL_PANIC_LONG_ID"] {
        let (image, trace) = capture(key);
        assert!(
            trace.contains("stack backtrace:\nexecutable load bias: 0x"),
            "{trace}"
        );
        assert!(
            trace.lines().any(|line| line
                .trim()
                .strip_prefix("0:")
                .is_some_and(|pc| pc.trim().starts_with("0x"))),
            "{trace}"
        );
        let (code, _, stderr) = symbolize(&fixture);
        assert_eq!(code, Some(2), "{stderr}");
        assert!(
            stderr.contains("panic backtrace is missing executable build ID or load bias"),
            "{stderr}"
        );
        if key == "HIRSEL_PANIC_NO_ID" {
            let (code, _, stderr) = symbolize(&image);
            assert_eq!(code, Some(2), "{stderr}");
            assert!(stderr.contains("executable has no build ID"), "{stderr}");
        }
    }

    // Separate absolute panic log path in another directory and invalid load bias refusal.
    let (fixture, valid_trace) = capture("HIRSEL_PANIC_FIXTURE");
    let other_dir = tempfile::tempdir().unwrap();
    let abs_log = other_dir.path().join("nested-panic.txt");
    fs::write(&abs_log, &valid_trace).unwrap();
    let (code, stdout, stderr) = hirsel_native_fixtures::process::tape_request(
        &[
            "prof".into(),
            "symbolize".into(),
            abs_log.to_str().unwrap().into(),
            fixture.to_str().unwrap().into(),
        ],
        dir.path(),
    );
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("panic_inline"), "{stdout}");

    let bad_bias = valid_trace.replacen(" load bias: 0x", " load bias: 0xZZZZ", 1);
    let bad_bias_log = other_dir.path().join("bad-bias.txt");
    fs::write(&bad_bias_log, bad_bias).unwrap();
    let (code, _, stderr) = hirsel_native_fixtures::process::tape_request(
        &[
            "prof".into(),
            "symbolize".into(),
            bad_bias_log.to_str().unwrap().into(),
            fixture.to_str().unwrap().into(),
        ],
        dir.path(),
    );
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("invalid panic executable load bias"),
        "{stderr}"
    );

    let oversized = other_dir.path().join("oversized.txt");
    fs::write(&oversized, vec![b'x'; 65_537]).unwrap();
    let (code, _, stderr) = hirsel_native_fixtures::process::tape_request(
        &[
            "prof".into(),
            "symbolize".into(),
            oversized.to_str().unwrap().into(),
            fixture.to_str().unwrap().into(),
        ],
        dir.path(),
    );
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("panic log exceeds 65536 bytes (65537 bytes)"),
        "{stderr}"
    );
}
