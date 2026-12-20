use super::super::admit::Tree;
use super::super::laws::{attempt, group};
use super::super::session::*;
use std::fs;
use std::path::Path;
use std::process::Command;

use std::time::{Duration, Instant};

struct LauncherProcess(std::process::Child);

impl Drop for LauncherProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn ask(session: &mut std::os::unix::net::UnixStream, request: Request) -> Event {
    use std::io::Read;
    write_frame(&mut *session, &request).unwrap();
    let mut len = [0; 4];
    session.read_exact(&mut len).unwrap();
    let len = u32::from_le_bytes(len) as usize;
    assert!(len <= MAX_FRAME, "launcher frame exceeded its limit");
    let mut frame = vec![0; len];
    session.read_exact(&mut frame).unwrap();
    Event::decode(&frame).unwrap()
}

fn bound_launcher(
    mut command: Command,
    state: &Path,
) -> (LauncherProcess, std::os::unix::net::UnixStream) {
    use std::os::unix::net::UnixStream;
    let control = state.join("control.sock");
    let mut launcher = LauncherProcess(
        command
            .args(["dev", "launcher", "--state"])
            .arg(state)
            .arg("--control")
            .arg(&control)
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(240);
    let mut session = loop {
        match UnixStream::connect(&control) {
            Ok(stream) => break stream,
            Err(error) => {
                assert!(
                    launcher.0.try_wait().unwrap().is_none(),
                    "launcher exited: {error}"
                );
                assert!(Instant::now() < end, "launcher control socket: {error}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    session
        .set_read_timeout(Some(Duration::from_secs(240)))
        .unwrap();
    let Event::Bound(owner, address, _) = ask(
        &mut session,
        Request::Bind(group(), String::new(), String::new()),
    ) else {
        panic!("group was not bound");
    };
    assert_eq!(owner, group());
    assert!(address.is_empty());
    (launcher, session)
}

#[path = "dedicated_image_laws.rs"]
mod dedicated_image_laws;

#[test]
fn cold_fleet_place_assembles_under_two_gib() {
    use hirsel_code_admission::parse_root;
    use hirsel_core_ids::ContentHash;

    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let state = super::super::private_dir(work.join("host")).unwrap();
    let app = work.join("app");
    fs::create_dir(&app).unwrap();
    fs::write(
        app.join("hirsel.hcfg"),
        include_bytes!("../testdata/fleet_journal/hirsel.hcfg"),
    )
    .unwrap();
    fs::write(
        app.join("main.hirsel"),
        include_bytes!("../testdata/fleet_journal/main.hirsel"),
    )
    .unwrap();
    let executable = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .join("hirsel")
        .canonicalize()
        .unwrap();
    let command = || {
        let mut command = Command::new(&executable);
        command
            .current_dir(work)
            .env("XDG_RUNTIME_DIR", work.join("run"))
            .env("XDG_CACHE_HOME", work.join("cache"))
            .env("HIRSEL_JOBS", "1")
            .env("HIRSEL_MEMORY_LIMIT", "2G");
        command
    };
    let mut build = command();
    build
        .args([
            "build",
            "app",
            "--entry",
            "hirsel.ai/fleet_journal_law@1/main/main",
            "--emit",
            "recipe",
            "--backend",
            "cranelift",
            "--code-store",
        ])
        .arg(state.join("code"))
        .args([
            "--dir",
            "live",
            "--set",
            "build.root_limit=2147483648",
            "--set",
            "place.n_place=1048576",
        ]);
    for grant in [
        "Net=Listen 127.0.0.0/8 0-65535",
        "Clock",
        "Random",
        "Telemetry",
        "Tasks",
        "Process",
        "Stderr",
    ] {
        build.args(["--grant", grant]);
    }
    let built = build.output().unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let root = parse_root(std::str::from_utf8(&built.stdout).unwrap().trim()).unwrap();
    let (_launcher, mut session) = bound_launcher(command(), &state);
    session
        .set_read_timeout(Some(Duration::from_secs(480)))
        .unwrap();
    let id = attempt(1);
    let admitted = ask(
        &mut session,
        Request::Admit(
            group(),
            id,
            Input::Publication(root.0.to_vec()),
            Approvals::default(),
            super::super::admit::fixture_deadline_ms(),
        ),
    );
    assert!(
        matches!(&admitted, Event::Admitted(a, got, ..) if *a == id && got == &root.0),
        "{admitted:?}"
    );
    let assembled = ask(&mut session, Request::Assemble(id, None));
    let Event::Assembled(a, key, digest, ..) = assembled else {
        panic!("{assembled:?}");
    };
    assert_eq!(a, id);
    let key = ContentHash(key.try_into().unwrap());
    let objects = super::super::objects::Records::read_only(&state.join("objects")).unwrap();
    let record = objects.assembly(key).unwrap();
    assert_eq!(record.recipe, root);
    assert_eq!(record.digest.0.as_slice(), digest);
    assert!(record.packed, "fleet Place must assemble as Packed only");
    assert!(
        objects.open_image(record.digest).is_err(),
        "packed fleet Place must not emit a standalone ELF"
    );
    let bytes = fs::read(objects.open_module(key, record.digest).unwrap()).unwrap();
    assert_eq!(
        hirsel_mod::Module::parse(&bytes).unwrap().header.coreir,
        root
    );
}
