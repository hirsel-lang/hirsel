use super::Launcher;
use super::admit::Tree;
use super::laws::{Rig, attempt, group};
use super::session::*;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "publish_bounds_laws.rs"]
mod publish_bounds_laws;

enum Compile {
    Normal,
    Held,
}

#[test]
fn source_publishes_with_the_normal_checker() {
    use super::stores::Stores;
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let core = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core")
        .canonicalize()
        .unwrap();
    let ffi = core.join("programs/ffi_laws");
    let exe = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_DEV_TEST_DRIVER").unwrap())
        .canonicalize()
        .unwrap();
    let cache = root.join("cache");
    let runtime_directory = root.join("run");
    let child = Arc::new(move |args: &[String], at: &Path| {
        let mut args = args.to_vec();
        if args[0] == "build" {
            args.extend(["--libraries".into(), core.to_string_lossy().into_owned()]);
        }
        let mut command = Command::new(&exe);
        command
            .args(args)
            .current_dir(at)
            .env("XDG_RUNTIME_DIR", &runtime_directory)
            .env("XDG_CACHE_HOME", &cache);
        command
    });
    let app = root.join("app");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        "pkg_v1.Package(name: \"local/app\", version: \"1.0.0\", min_hirsel: \"0.4.4\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [])\n",
    )
    .unwrap();
    let main = |body: &str| {
        fs::write(
            app.join("main.hirsel"),
            format!("pub fn main() -> Result[(), Exit] {{ {body} }}\n"),
        )
        .unwrap();
    };
    let oracle = |args: &[&str]| {
        let path = |name: &str| {
            root.join("oracle")
                .join(name)
                .to_string_lossy()
                .into_owned()
        };
        let mut args: Vec<String> = args.iter().map(|&a| a.to_owned()).collect();
        args.extend(["--package-store".into(), path("packages")]);
        if args[0] == "build" {
            args.extend([
                "--store".into(),
                path("compiler"),
                "--code-store".into(),
                path("code"),
            ]);
        }
        let output = child(&args, &app).output().unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let tree = || {
        let files = ["hirsel.hcfg", "hirsel.lock", "main.hirsel"]
            .map(|name| (name.to_owned(), fs::read(app.join(name)).unwrap()));
        Tree {
            package: ".".into(),
            files: files.into(),
            ..Tree::default()
        }
        .encode()
    };

    main("Ok(())");
    let (status, stdout, stderr) = oracle(&["lock", "."]);
    assert_eq!(status, Some(0), "{stdout}\n{stderr}");
    let (status, stdout, stderr) = oracle(&["build", "--emit", "recipe", ".", "--frozen"]);
    assert_eq!(status, Some(0), "{stdout}\n{stderr}");
    let published = hirsel_code_admission::parse_root(stdout.trim()).unwrap();

    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    let compile = Arc::clone(&child);
    let mode = Arc::new(Mutex::new(Compile::Normal));
    let next = mode.clone();
    let pids = root.join("pids");
    let marker = pids.clone();
    let compiler: super::Compiler = Arc::new(move |args: &[String]| {
        let command = compile(args, Path::new("/"));
        match *next.lock().unwrap() {
            Compile::Normal => Ok(command),
            Compile::Held => {
                let mut held = Command::new("sh");
                held.args([
                    "-ec",
                    r#"
                    marker=$1
                    shift
                    "$@"
                    sleep 30 &
                    printf '%s %s\n' "$$" "$!" > "$marker.tmp"
                    mv "$marker.tmp" "$marker"
                    wait
                "#,
                    "hirsel-source-law",
                ])
                .arg(&marker)
                .arg(command.get_program())
                .args(command.get_args())
                .envs(command.get_envs().filter_map(|(k, v)| v.map(|v| (k, v))));
                Ok(held)
            }
        }
    });
    let mut rig = source_rig(dir, &state, compiler);
    let admit_with = |rig: &mut Rig<Stores>, n: u64, bytes: Vec<u8>, approvals: Approvals| {
        submit(rig, n, Input::Source(bytes, false), approvals)
    };
    let admit = |rig: &mut Rig<Stores>, n: u64, bytes: Vec<u8>| {
        admit_with(rig, n, bytes, Approvals::default())
    };
    for n in [1, 2] {
        let answered = admit(&mut rig, n, tree());
        assert!(
            matches!(answered.as_slice(), [Event::Admitted(a, root, ..)]
                if *a == attempt(n) && root == &published.0),
            "source {n} did not admit as {published:?}: {answered:?}"
        );
    }

    main("1u64");
    let (status, _, diagnostic) = oracle(&["build", "--emit", "recipe", ".", "--frozen"]);
    assert!(status.is_some_and(|s| s != 0) && !diagnostic.is_empty());
    let recipes = || -> BTreeSet<PathBuf> {
        let code = CodeStore::new(state.join("code"));
        let kind = code
            .path(ObjectKind::Recipe, published)
            .parent()
            .unwrap()
            .to_owned();
        fs::read_dir(kind)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect()
    };
    let before = recipes();
    let answered = admit(&mut rig, 3, tree());
    assert!(
        matches!(answered.as_slice(), [Event::AdmissionFailed(a, Failure::Uncompiled(text))]
            if *a == attempt(3) && text.contains(diagnostic.trim())),
        "a type error was not refused with {diagnostic:?}: {answered:?}"
    );
    assert_eq!(recipes(), before, "a refused source recorded a recipe");
    let mut missing_lock = Tree::decode(&tree()).unwrap();
    missing_lock.files.retain(|(path, _)| path != "hirsel.lock");
    let answered = admit(&mut rig, 4, missing_lock.encode());
    assert!(
        matches!(answered.as_slice(), [Event::AdmissionFailed(a, Failure::Uncompiled(text))]
            if *a == attempt(4) && text.contains("hirsel.lock")),
        "a tree without its frozen lock was not refused: {answered:?}"
    );

    let large = format!(
        "pub fn main() -> Result[(), Exit] {{ Ok(()) }}\nfn filler() {{ {} }}",
        "();".repeat(1_300_000)
    );
    fs::write(app.join("main.hirsel"), large).unwrap();
    let cap = match hirsel_pack::TARGET.os() {
        hirsel_core_layout::Os::Linux => 8 << 20,
        hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => 32 << 20,
    };
    let answered = admit_with(
        &mut rig,
        6,
        tree(),
        Approvals {
            publish: Some(PublishLimits {
                cpu_seconds: 60,
                memory_bytes: cap,
                wall_ms: 60_000,
            }),
            ..Approvals::default()
        },
    );
    assert!(
        matches!(answered.as_slice(), [Event::AdmissionFailed(a, Failure::Limited(PublishChild::Build, PublishLimit::Memory(got), text))]
            if *a == attempt(6) && *got == cap && text.contains("local/app@1/main/main")
                && text.contains("reached (HIRSEL_MEMORY_LIMIT)")),
        "a capped compile did not report exhaustion for local/app@1/main/main: {answered:?}"
    );
    assert_eq!(recipes(), before, "an exhausted compile recorded a recipe");

    main("Error(Exit(status: 7u8))");
    *mode.lock().unwrap() = Compile::Held;
    assert!(
        rig.ask(Request::Admit(
            group(),
            attempt(7),
            Input::Source(tree(), false),
            Approvals::default(),
            super::admit::fixture_deadline_ms(),
        ))
        .is_empty()
    );
    let end = Instant::now() + Duration::from_secs(10);
    let (leader, descendant) = loop {
        if let Ok(pids) = fs::read_to_string(&pids) {
            let (leader, descendant) = pids.trim().split_once(' ').unwrap();
            break (
                leader.parse::<libc::pid_t>().unwrap(),
                descendant.parse::<libc::pid_t>().unwrap(),
            );
        }
        assert!(Instant::now() < end, "the held compile never started");
        rig.launcher.turn(Duration::from_millis(20)).unwrap();
        assert!(rig.launcher.take_events().is_empty());
    };
    let leader_exists = || crate::host::fixtures::zombie(leader).is_some();
    let desc_alive = || crate::host::fixtures::zombie(descendant) == Some(false);
    assert!(leader_exists() && desc_alive());
    assert!(rig.ask(Request::Release(attempt(7))).is_empty());
    let source_clean = || fs::read_dir(state.join("source")).unwrap().next().is_none();
    let end = Instant::now() + Duration::from_secs(10);
    while leader_exists() || desc_alive() || !source_clean() {
        assert!(
            Instant::now() < end,
            "compile group was not cleaned up: {leader}, {descendant}"
        );
        rig.launcher.turn(Duration::from_millis(20)).unwrap();
        assert!(rig.launcher.take_events().is_empty());
    }
    assert_eq!(recipes(), before, "a cancelled compile recorded a recipe");
    for dir in ["images", "assemblies"] {
        assert!(
            fs::read_dir(state.join("objects").join(dir))
                .unwrap()
                .next()
                .is_none()
        );
    }
    *mode.lock().unwrap() = Compile::Normal;

    let ffi_manifest = fs::read_to_string(ffi.join("hirsel.hcfg")).unwrap();
    let doc = hirsel_pkg::package_manifest::package_document(ffi_manifest.as_bytes(), &mut false)
        .unwrap();
    let tests = doc
        .replace(
            &[hirsel_config_schema::PathPart::Field("tests".into())],
            "None",
            Default::default(),
        )
        .unwrap()
        .unwrap();
    let manifest = tests.apply(&ffi_manifest);
    fs::write(app.join("hirsel.hcfg"), manifest).unwrap();
    let mut names = vec!["hirsel.hcfg", "hirsel.lock"];
    for file in [
        "main.hirsel",
        "laws.hirsel",
        "native.hirsel",
        "libffi_laws.a",
        "libffi_laws-aarch64-apple-darwin.a",
    ] {
        fs::copy(ffi.join(file), app.join(file)).unwrap();
        names.push(file);
    }
    let (status, stdout, stderr) = oracle(&["lock", "."]);
    assert_eq!(status, Some(0), "{stdout}\n{stderr}");
    let ffi_source = Tree {
        package: ".".into(),
        files: names
            .into_iter()
            .map(|name| (name.to_owned(), fs::read(app.join(name)).unwrap()))
            .collect(),
        ..Tree::default()
    };
    let answered = admit(&mut rig, 5, ffi_source.encode());
    assert!(
        matches!(answered.as_slice(), [Event::AdmissionFailed(a, Failure::Uncompiled(text))]
            if *a == attempt(5) && text.contains("not granted: Foreign[hirsel.ai/ffi_laws@1/laws/Laws]")),
        "Foreign source without a grant was not refused: {answered:?}"
    );
    assert_eq!(recipes(), before, "refused source recorded a recipe");
}

fn source_rig(
    dir: tempfile::TempDir,
    state: &Path,
    compiler: super::Compiler,
) -> Rig<super::stores::Stores> {
    use super::stores::Stores;
    let stores = Stores::open(
        crate::fixtures::identity_for_test(),
        state,
        std::time::Duration::from_secs(86400),
    )
    .unwrap();
    let admission = super::Admission::open(
        crate::fixtures::identity_for_test(),
        state,
        stores.records(),
        super::limits(),
        1 << 20,
        Default::default(),
    )
    .unwrap()
    .compile_with(compiler);
    let launcher = Launcher::new(state, super::Lifecycle::Leader, || Ok(stores)).unwrap();
    let mut rig = Rig { dir, launcher };
    rig.launcher.admit_with(admission).unwrap();
    assert_eq!(
        rig.ask(Request::Bind(group(), String::new(), String::new())),
        [Event::Bound(group(), String::new(), String::new())]
    );
    rig
}

fn submit(
    rig: &mut Rig<super::stores::Stores>,
    next: u64,
    input: Input,
    approvals: Approvals,
) -> Vec<Event> {
    let mut seen = rig.ask(Request::Admit(
        group(),
        attempt(next),
        input,
        approvals,
        super::admit::fixture_deadline_ms(),
    ));
    let end = Instant::now() + Duration::from_secs(240);
    while !seen.iter().any(|e| {
        matches!(
            e,
            Event::Admitted(..) | Event::PublishAdmitted(..) | Event::AdmissionFailed(..)
        )
    }) {
        assert!(Instant::now() < end, "timed out with {seen:?}");
        rig.launcher.turn(Duration::from_millis(50)).unwrap();
        seen.extend(rig.launcher.take_events());
    }
    rig.ask(Request::Release(attempt(next)));
    seen
}
