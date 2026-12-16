use super::super::{lower_place, tests::dev};
use super::*;
use crate::app_dev::{
    self, Build, Built, PlaceCatalog, Places, Processes, ReadyChannel, Reservations,
};
use crate::request::launch::dev::{
    sdk_outputs::Outputs,
    sdk_outputs_tests::{embedded, release},
    session::Release,
    workspace::Output,
};
use hirsel_core_driver::app::{Command, Discovery, Evaluator, Selection, discover};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use std::cell::RefCell;
use std::fs;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

fn http_release(byte: u8) -> ([u8; 32], hirsel_sdk::Describe) {
    use crate::request::launch::dev::session_tests::exported;
    use hirsel_sdk::{EntryKind, HttpBinding, HttpMethod, HttpMode};
    let (id, mut description) = release(byte);
    let export = exported(EntryKind::Compute, "demo@1/main/ping()", 1, 2, None);
    let mut entry = export.identity.clone();
    entry.extend(export.args_fp().to_le_bytes());
    entry.extend(export.result_fp().to_le_bytes());
    entry.push(0);
    description.exported.push(export);
    description.bindings.push(HttpBinding {
        op: "ping".into(),
        method: HttpMethod::Get,
        path: "/ping".into(),
        entry,
        fields: vec![],
        mode: HttpMode::Read,
        ok_status: 200,
        error_status: 400,
        body_max: 1024,
        arg_max: 1024,
        deadline_ms: 1000,
        steps: 1000,
        defaults: vec![],
    });
    (id, description)
}

struct Fixture<'a> {
    inputs: &'a Inputs,
    output: &'a [Output],
    writer: RefCell<Option<Outputs>>,
    built: RefCell<Vec<String>>,
    consumer: &'a str,
    index: &'a Path,
    foreground: bool,
    fail: bool,
    stale: bool,
}

impl Fixture<'_> {
    fn active(&self) -> ([u8; 32], hirsel_sdk::Describe) {
        if self.stale {
            http_release(2)
        } else {
            release(2)
        }
    }
}

impl Places for &Fixture<'_> {
    type Served = ();
    fn serve(&mut self, key: &str, _: TcpListener, _: Vec<String>, _: &[u8; 32]) -> io::Result<()> {
        let current = self.inputs.current(key);
        current
            .lock()
            .unwrap()
            .ready
            .start(Instant::now() + Duration::from_secs(10));
        let (id, description) = self.active();
        current
            .lock()
            .unwrap()
            .serve(Release::Place(Arc::new(description)), id);
        self.writer.replace(Some(Outputs::new(1, current)));
        assert!(!self.inputs.ready(self.consumer)?);
        Ok(())
    }
    fn stop_all(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Build for &Fixture<'_> {
    fn sdk_ready(&self, key: &str) -> io::Result<bool> {
        self.inputs.ready(key)
    }

    fn program(&mut self, key: &str) -> io::Result<Built> {
        self.built.borrow_mut().push(key.to_owned());
        let path = self.output[0].path();
        if key == "zz" {
            // Only independent progress can release the publisher.
            let (id, description) = self.active();
            let mut writer = self.writer.borrow_mut();
            let errors = writer
                .as_mut()
                .unwrap()
                .publish(self.output, id, &description);
            assert_eq!(errors.len(), usize::from(self.fail));
        } else {
            assert_eq!(key, self.consumer);
            assert_eq!(embedded(path), 2);
        }
        self.inputs.record(key)?;
        let script = if key == "zz" {
            "exec sleep 30"
        } else if self.foreground {
            r#"echo "$1"/*.js > "$2" && read -r done"#
        } else {
            r#"echo "$1"/*.js > "$2" && exec sleep 30"#
        };
        Ok(Built {
            image: "/bin/sh".into(),
            argv: vec![
                "/bin/sh".into(),
                "-c".into(),
                script.into(),
                "sh".into(),
                path.into(),
                self.index.into(),
            ],
            env: vec![],
        })
    }
}

fn mixed(consumer: &str, foreground: bool, stale: bool, fail: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let output = root.join("web/sdk");
    let grant = if foreground { "ReadOnlyDir" } else { "Dir" };
    fs::write(
        root.join("hirsel.hcfg"),
        r#"pkg_v1.Workspace(members: ["worker", "other", "service"])"#,
    )
    .unwrap();
    for (name, grants, params) in [
        (
            "worker",
            format!("{grant}({:?})", root.join("web")),
            "files: Dir",
        ),
        (
            "other",
            format!("ReadOnlyDir({:?})", root.join("web-extra")),
            "files: Dir",
        ),
        ("service", String::new(), ""),
    ] {
        let path = root.join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("hirsel.hcfg"), format!(r#"pkg_v1.Package(name: "local/{name}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([{grants}]))))"#)).unwrap();
        fs::write(
            path.join("main.hirsel"),
            format!("pub fn main({params}) -> Result[(), ()] {{ Ok(()) }}\n"),
        )
        .unwrap();
    }
    let kind = if foreground { "entry" } else { "local_program" };
    fs::write(
        root.join("app.hirsel"),
        format!(
            r#"pub fn compose() -> app.App {{
        let service = app.place("m", "service")
        let worker = app.program("{consumer}", "worker")
        let other = app.program("zz", "other")
        app.new("demo", [
            app.{kind}(worker),
            app.local(service),
            app.sdk(service, "ts", "web/sdk"),
            app.local_program(other),
        ])
    }}
"#
        ),
    )
    .unwrap();
    let compiler = CompilerIdentity::new(ContentHash::of_bytes(b"dev sdk test"));
    let store = tempfile::tempdir().unwrap();
    let mut evaluator = Evaluator::new(compiler, store.path()).unwrap();
    let Discovery::Composition(capture) = discover(root, Path::new(".")).unwrap() else {
        panic!()
    };
    let app = evaluator
        .check(
            &capture,
            &Selection {
                command: Command::Dev,
                members: [consumer, "m", "zz"].map(String::from).into(),
                ..Default::default()
            },
        )
        .unwrap();
    let plan = SessionPlan::from_checked(&app, &BTreeSet::new()).unwrap();
    let place = plan.members.iter().find(|m| m.key == "m").unwrap();
    let member = lower_place(compiler, &dev(&[]), &app, root, place, &mut vec![]).unwrap();
    let places = BTreeMap::from([("m".into(), member)]);
    let outputs = &places["m"].options.sdk;
    if stale {
        outputs[0].write(&release(1).1).unwrap();
        assert_eq!(embedded(&output), 1);
    }
    assert!(!output.join("http.js").exists());
    if fail {
        fs::write(output.join("keep.txt"), "keep").unwrap();
    }
    let inputs = Inputs::derive(&plan, &capture, &places).unwrap();
    let fixture = Fixture {
        inputs: &inputs,
        output: outputs,
        writer: RefCell::new(None),
        built: RefCell::new(vec![]),
        consumer,
        index: &root.join("index"),
        foreground,
        stale,
        fail,
    };
    let shared = Reservations::default();
    let mut processes = Processes::new(&fixture, shared.clone());
    let channel = ReadyChannel::bind().unwrap();
    let started = app_dev::start(
        &evaluator,
        &app,
        &mut |_, _| Ok([0; 32]),
        &mut processes,
        PlaceCatalog::new(&fixture, shared),
        app_dev::Options {
            mode: (),
            receipts: Default::default(),
        },
        channel.address().unwrap(),
    );
    if fail {
        let Err(error) = started else {
            panic!("failed publication allowed startup")
        };
        assert!(error.to_string().contains("needs SDK"), "{error}");
        assert_eq!(embedded(&output), 1);
        assert!(processes.pid("zz").is_some());
        assert_eq!(*fixture.built.borrow(), ["zz"]);
    } else {
        let (_, fg) = started.unwrap();
        assert_eq!(fg.is_some(), foreground);
        let foreground_child = fg.map(|launch| {
            let built = (&fixture).program(&launch.key).unwrap();
            app_dev::command(&built, &launch)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        });
        let until = Instant::now() + Duration::from_secs(5);
        let index = loop {
            if let Ok(index) = fs::read_to_string(fixture.index)
                && index.ends_with('\n')
            {
                break index;
            }
            assert!(Instant::now() < until, "missing startup index");
            std::thread::sleep(Duration::from_millis(10));
        };
        let indexed = |file: &str| {
            index
                .split_whitespace()
                .any(|name| Path::new(name) == output.join(file))
        };
        assert!(indexed("entries.js"), "{index}");
        assert_eq!(indexed("http.js"), stale, "{index}");
        assert_eq!(processes.pid(consumer).is_some(), !foreground);
        let current = inputs.current("m");
        let mut writer = fixture.writer.borrow_mut();
        let writer = writer.as_mut().unwrap();
        let (id, description) = release(3);
        current
            .lock()
            .unwrap()
            .serve(Release::Place(Arc::new(release(3).1)), id);
        assert!(!inputs.ready(consumer).unwrap());
        assert!(inputs.restart_needed(|_| true).is_empty());
        assert!(writer.publish(outputs, id, &description).is_empty());
        assert_eq!(embedded(&output), 3);
        assert!(!output.join("http.js").exists());
        assert_eq!(inputs.restart_needed(|_| true), [consumer]);
        let (id, description) = http_release(4);
        current
            .lock()
            .unwrap()
            .serve(Release::Place(Arc::new(http_release(4).1)), id);
        assert!(writer.publish(outputs, id, &description).is_empty());
        assert!(output.join("http.js").is_file());
        assert_eq!(fs::read_to_string(fixture.index).unwrap(), index);
        assert_eq!(inputs.restart_needed(|_| true), [consumer]);
        if let Some(mut child) = foreground_child {
            assert!(child.try_wait().unwrap().is_none());
            child.wait().unwrap();
        }
        assert!(inputs.restart_needed(|_| true).is_empty());
        assert_eq!(*fixture.built.borrow(), ["zz", consumer]);
    }
    processes.stop_all();
    assert!(processes.pid("zz").is_none());
}

#[test]
fn foreground_requires_its_active_sdk_on_cold_start_and_restart() {
    for key in ["a", "z"] {
        for stale in [false, true] {
            mixed(key, true, stale, false);
        }
    }
}

#[test]
fn background_requires_its_active_sdk_in_either_provider_order() {
    for key in ["a", "z"] {
        for stale in [false, true] {
            mixed(key, false, stale, false);
        }
    }
}

#[test]
fn failed_write_refuses_only_the_consumer_before_session_rollback() {
    for foreground in [false, true] {
        mixed("a", foreground, true, true);
    }
}

#[test]
fn relative_grants_use_the_invocation_directory_and_detect_cycles() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("public/sdk");
    let mut inputs = Inputs::default();
    inputs
        .bind(
            "consumer",
            &[Grant::ReadOnlyDir("public".into())],
            dir.path(),
            &[("service", &output)],
        )
        .unwrap();
    assert!(!inputs.ready("consumer").unwrap());
    assert!(inputs.ready("other").unwrap());
    let member = |key: &str, runtime, waits| app_dev::Member {
        key: key.into(),
        runtime,
        waits,
        package: ".".into(),
        foreground: false,
        exports: vec![],
        args: vec![],
        env: vec![],
    };
    let plan = SessionPlan {
        workspace: dir.path().into(),
        app: "demo".into(),
        disconnected: false,
        members: vec![
            member("consumer", Runtime::Program, vec![]),
            member(
                "service",
                Runtime::Place,
                vec![("consumer".into(), app_dev::Predicate::Started)],
            ),
        ],
        tools: vec![],
    };
    assert!(
        inputs
            .check(&plan)
            .unwrap_err()
            .to_string()
            .contains("cyclic")
    );
    let current = inputs.current("service");
    let start = Instant::now();
    let mut releases = current.lock().unwrap();
    releases.ready.start(start);
    releases.ready.queue(start - Duration::from_secs(5));
    drop(releases);
    assert!(!inputs.ready("consumer").unwrap());
    current.lock().unwrap().ready.resume(Instant::now());
    assert!(!inputs.ready("consumer").unwrap());
    current.lock().unwrap().ready.start(Instant::now());
    assert!(
        inputs
            .ready("consumer")
            .unwrap_err()
            .to_string()
            .contains("in time")
    );
}

#[test]
fn identity_digest_and_each_publication_must_match_even_after_a_partial_edit() {
    use crate::request::launch::dev::workspace::SdkLanguage;
    let dir = tempfile::tempdir().unwrap();
    let mut inputs = Inputs::default();
    let outputs = ["one", "two"]
        .map(|name| Output::resolve(dir.path(), SdkLanguage::Ts(name.into()), None).unwrap());
    let paths = outputs.each_ref().map(|o| ("service", o.path()));
    for (consumer, root) in [("both", "."), ("first", "one"), ("second", "two")] {
        inputs
            .bind(consumer, &[Grant::Dir(root.into())], dir.path(), &paths)
            .unwrap();
    }
    let current = inputs.current("service");
    let mut writer = Outputs::new(2, current.clone());
    let serve = |id, byte| {
        current
            .lock()
            .unwrap()
            .serve(Release::Place(Arc::new(release(byte).1)), [id; 32])
    };
    serve(2, 2);
    for (identity, digest) in [(1, 2), (2, 1)] {
        assert!(
            writer
                .publish(&outputs, [identity; 32], &release(digest).1)
                .is_empty()
        );
        assert!(!inputs.ready("both").unwrap());
    }
    assert!(writer.publish(&outputs, [2; 32], &release(2).1).is_empty());
    for key in ["both", "first", "second"] {
        inputs.record(key).unwrap();
    }
    serve(3, 3);
    fs::write(outputs[1].path().join("keep.txt"), "keep").unwrap();
    assert_eq!(writer.publish(&outputs, [3; 32], &release(3).1).len(), 1);
    assert!(inputs.ready("first").unwrap());
    assert!(inputs.ready("both").is_err());
    assert!(inputs.ready("second").is_err());
    assert_eq!(inputs.restart_needed(|_| true), ["both", "first"]);
    assert_eq!(embedded(outputs[1].path()), 2);
    assert_eq!(writer.refuse(&outputs, "no Runner Place").len(), 2);
    assert!(
        inputs
            .ready("first")
            .unwrap_err()
            .to_string()
            .contains("no Runner Place")
    );
}
