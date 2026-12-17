//! Exercise the resident worker before Stage, when the preceding Place is still serving.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::{fs, net::Shutdown};

const EDITS: usize = 50;
const SLACK: u64 = 32 << 20;

fn edit(app: &Path, originals: &[(&str, String)], generation: usize) {
    let (file, from, to) = match generation % 2 {
        1 => (
            "main.hirsel",
            "owner: \"local\"",
            format!("owner: \"edit-{generation}\""),
        ),
        _ => (
            "auth.hirsel",
            "\"place-starter\"",
            format!("\"place-starter-{generation}\""),
        ),
    };
    let (_, original) = originals.iter().find(|(name, _)| *name == file).unwrap();
    assert_eq!(original.matches(from).count(), 1, "{file}");
    fs::write(app.join(file), original.replace(from, &to)).unwrap();
}

#[test]
fn packed_body_edits_keep_the_worker_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let hirsel = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .join("hirsel")
        .canonicalize()
        .unwrap();
    let created = Command::new(&hirsel)
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .args(["new", "app", "--place"])
        .status()
        .unwrap();
    assert!(created.success());
    let app = dir.path().join("app");
    let originals = ["main.hirsel", "auth.hirsel"]
        .map(|file| (file, fs::read_to_string(app.join(file)).unwrap()));
    let worker = |cache: &str, log: &Path| {
        let (parent, socket) = UnixStream::pair().unwrap();
        let child = Command::new(&hirsel)
            .current_dir(&app)
            .arg("--dev-build-worker")
            .env("XDG_CACHE_HOME", dir.path().join(cache))
            .env("HIRSEL_MEMORY_LIMIT", "4G")
            .env("HIRSEL_TRACE_REQUEST_PHASES", "1")
            .stdin(Stdio::from(OwnedFd::from(socket)))
            .stdout(Stdio::null())
            .stderr(fs::File::create(log).unwrap())
            .spawn()
            .unwrap();
        (child, BufReader::new(parent))
    };
    let build = |channel: &mut BufReader<UnixStream>,
                 store: &str,
                 image: &Path,
                 active: Value,
                 log: &Path| {
        let args = json!([
            "build",
            ".",
            "--backend",
            "cranelift",
            "--store",
            dir.path().join(store),
            "--emit",
            "module",
            "--code-store",
            dir.path().join("code"),
            "--output",
            image
        ]);
        writeln!(channel.get_mut(), "{}", json!([args, { "Build": active }])).unwrap();
        let mut reply = String::new();
        loop {
            reply.clear();
            channel.read_line(&mut reply).unwrap();
            let response = serde_json::from_str::<Value>(&reply).unwrap_or(Value::Null);
            if response.get("Admitted").is_some() {
                continue;
            }
            break response["Finished"]
                .get("Built")
                .cloned()
                .unwrap_or_else(|| {
                    let log = fs::read_to_string(log).unwrap();
                    let lines = log.lines().collect::<Vec<_>>();
                    panic!(
                        "dev reply {reply}: {}",
                        lines[lines.len().saturating_sub(30)..].join("\n")
                    )
                });
        }
    };
    let log = dir.path().join("worker.log");
    let (child, mut channel) = worker("cache", &log);
    let mut active = Value::Null;
    let mut previous_root = None;
    let mut resident_image = None;
    for generation in 0..=EDITS {
        if generation > 0 {
            edit(&app, &originals, generation);
        }
        let image = dir.path().join("gen.mod");
        active = build(&mut channel, "compiler", &image, active, &log);
        let bytes = fs::read(&image).unwrap();
        let module = hirsel_mod::Module::parse(&bytes).unwrap();
        assert_ne!(previous_root, Some(module.header.coreir));
        previous_root = Some(module.header.coreir);
        resident_image = Some(hirsel_mod::digest(&bytes));
        fs::remove_file(&image).unwrap();
    }
    channel.get_ref().shutdown(Shutdown::Write).unwrap();
    let peak = peak_rss(child);
    let log = fs::read_to_string(log).unwrap();
    let settled = log
        .lines()
        .filter_map(|line| line.strip_prefix("hirsel-dev-settled "))
        .map(|line| {
            let settled = serde_json::from_str::<Value>(line).unwrap();
            let bytes = |name: &str| settled[name].as_u64().unwrap();
            [
                bytes("resident_bytes"),
                bytes("anonymous_bytes"),
                bytes("file_bytes"),
                bytes("peak_bytes"),
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(settled.len(), EDITS + 1);
    let mib = |at: usize| settled[at].map(|bytes| bytes >> 20);
    let raised = settled
        .iter()
        .enumerate()
        .scan(0, |before, (generation, bytes)| {
            let rise = bytes[3].saturating_sub(*before);
            *before = bytes[3];
            Some((rise > SLACK / 8).then_some((generation, bytes[3] >> 20)))
        })
        .flatten()
        .collect::<Vec<_>>();
    let summary = format!(
        "peak {} MiB, raised at (edit, MiB) {raised:?}; settled MiB [total, anonymous, file, peak] at edit 5 {:?}, at edit {EDITS} {:?}",
        peak >> 20,
        mib(5),
        mib(EDITS)
    );
    for (kind, name) in ["total", "anonymous", "file-backed"]
        .into_iter()
        .enumerate()
    {
        let base = settled[5][kind];
        for (generation, bytes) in settled.iter().enumerate().skip(5) {
            assert!(
                bytes[kind] <= base + SLACK,
                "{name} bytes grew by {} MiB at edit {generation}; {summary}",
                (bytes[kind] - base) >> 20
            );
        }
    }
    let clean = dir.path().join("clean.mod");
    let clean_log = dir.path().join("clean.log");
    let (mut fresh, mut channel) = worker("clean-cache", &clean_log);
    build(
        &mut channel,
        "clean-compiler",
        &clean,
        Value::Null,
        &clean_log,
    );
    drop(channel);
    assert!(fresh.wait().unwrap().success());
    assert_eq!(
        resident_image,
        Some(hirsel_mod::digest(&fs::read(clean).unwrap()))
    );
    let mut checks = Vec::new();
    let mut compiled = Vec::new();
    for line in log
        .lines()
        .filter_map(|line| line.strip_prefix("hirsel-build-work "))
    {
        let work: Value = serde_json::from_str(line).unwrap();
        if let Some(count) = work["body_checks"].as_u64() {
            checks.push(count);
        }
        if let Some(count) = work["native"]["objects_compiled"].as_u64() {
            compiled.push(count);
        }
    }
    assert_eq!(checks.len(), EDITS + 1, "{checks:?}");
    assert!(
        checks[0] > 1 && checks[1..].iter().all(|&count| count == 1),
        "{checks:?}"
    );
    assert_eq!(compiled.len(), EDITS + 1, "{compiled:?}");
    assert!(
        compiled[1..]
            .iter()
            .all(|&count| count > 0 && count < compiled[0]),
        "{compiled:?}"
    );
    assert!(peak < 2560 << 20, "{summary}");
}

/// Reap this worker and take its own lifetime high-water mark, including
/// transients between replies. Other tests may have children in flight.
fn peak_rss(child: std::process::Child) -> u64 {
    let pid = child.id() as libc::pid_t;
    let mut status = 0;
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    loop {
        // SAFETY: this test owns the unreaped child and both out-pointers.
        if unsafe { libc::wait4(pid, &mut status, 0, usage.as_mut_ptr()) } == pid {
            break;
        }
        assert_eq!(
            std::io::Error::last_os_error().kind(),
            std::io::ErrorKind::Interrupted
        );
    }
    assert!(
        libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
        "{status}"
    );
    // SAFETY: wait4 returned this child's usage above.
    let peak = unsafe { usage.assume_init() }.ru_maxrss as u64;
    match crate::host::HOST_TARGET.os() {
        hirsel_core_layout::Os::Linux => peak << 10,
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => peak,
    }
}
