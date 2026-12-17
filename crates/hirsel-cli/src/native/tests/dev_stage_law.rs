use super::{Dev, File, PUBLIC, PackageLaw, Path, fs, place_starter};
use hirsel_test_platform::fault::{Action, CONTROLLER_FLAG, Controller, Plan, Point};
use std::time::Duration;

const UNCERTAIN: &str = "hirsel dev: stage outcome uncertain";

/// The activation of each release a dev log reports serving, in order.
fn activations(log: &str) -> Vec<u64> {
    log.lines()
        .filter_map(|line| line.strip_prefix("hirsel dev: serving generation "))
        .map(|rest| {
            let (_, rest) = rest.split_once(", activation ").unwrap();
            rest.split_once(',').unwrap().0.parse().unwrap()
        })
        .collect()
}

/// Wait until `dev` has served `count` releases.
fn served(dev: &mut Dev, count: usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    while activations(&dev.log()).len() < count {
        assert!(
            dev.child.try_wait().unwrap().is_none() && std::time::Instant::now() < deadline,
            "waiting for release {count}\n{}",
            dev.log()
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn only_child(parent: &Path) -> std::path::PathBuf {
    let mut entries = fs::read_dir(parent).unwrap();
    let child = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none(), "multiple entries in {parent:?}");
    child
}

/// A packed stage answer that names the serving activation, or the serving
/// release's Describe, is never published as the edit: dev stops the Place and
/// recovers what the Store installed, at the one activation the stage made. With
/// neither retained image loadable, recovery stays pending.
#[test]
fn package_dev_packed_stage_recovers_misreported_answers() {
    let law = PackageLaw::new();
    let hirsel = place_starter::input("HIRSEL_PLACE_FAULT_INSTALL").join("hirsel");
    let cli = place_starter::starter_at(&law, hirsel);
    let source = law.path("app/main.hirsel");
    let text = include_str!("../../testdata/dev_empty.hirsel");
    let edit = |reply: &str| {
        fs::write(&source, text.replace("\"before\"", &format!("\"{reply}\""))).unwrap()
    };
    fs::write(&source, text).unwrap();
    let invocation = std::cell::Cell::new(0);
    let fault = |label: &str, action: Action| {
        invocation.set(invocation.get() + 1);
        let plan = Plan {
            invocation: invocation.get(),
            point: Point::DevStageReply,
            action,
            occurrence: 1,
        };
        let (output, error) = (
            law.path(&format!("{label}.stdout")),
            law.path(&format!("{label}.stderr")),
        );
        let (controller, child) = Controller::spawn(plan, Duration::from_secs(300), |fd| {
            let mut command = cli(CONTROLLER_FLAG);
            command
                .args([&fd.to_string(), "dev", "--backend", "cranelift"])
                .arg("--platform-host")
                .arg(place_starter::platform_host())
                .stdout(File::create(&output).unwrap())
                .stderr(File::create(&error).unwrap());
            command
        })
        .unwrap();
        let mut dev = Dev {
            child,
            output,
            error,
            controller: Some(controller),
        };
        dev.wait_for(PUBLIC);
        dev
    };

    let mut command = cli("dev");
    command.args(["--backend", "cranelift"]);
    let mut control = place_starter::launch_dev(&law, command);
    control.wait_for(PUBLIC);
    let member = only_child(&only_child(&law.path("app/.hirsel-dev/apps")).join("members"));
    let state = || -> serde_json::Value {
        serde_json::from_slice(&fs::read(member.join("state.json")).unwrap()).unwrap()
    };
    let image = |reference: &serde_json::Value| {
        let number = reference["number"].as_u64().unwrap();
        member.join(format!("gen/{number}/place"))
    };
    let first = activations(&control.log())[0];
    let output = fs::read_to_string(&control.output).unwrap();
    let public = place_starter::address(&output, PUBLIC);
    law.write(
        "empty.mjs",
        r#"
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync} from 'node:fs';
import {setTimeout as delay} from 'node:timers/promises';
import {openPlace} from './app/web/dist/sdk/main/place.js';
import {MemoryStorage} from './app/web/dist/sdk/client/memory.js';
import {Frame} from './app/web/dist/sdk/client/protocol/frame.js';

globalThis.location = new URL(process.argv[2]);
let socket;
const place = await openPlace('/hirsel', {
  profile: 'dev', storage: new MemoryStorage(), crashDurable: false,
  socket(endpoint, protocols) {
    assert.equal(socket, undefined, 'unexpected reconnect');
    socket = new WebSocket(endpoint, protocols);
    socket.addEventListener('message', ({data}) =>
      assert.notEqual(Frame.decode(new Uint8Array(data)).tag, 'Reset'));
    return socket;
  },
});
try {
  const deadline = Date.now() + 300000;
  await place.whenReady();
  const reply = place.subscribeDecoded.modules.main.entries.greeting(undefined);
  for (const expected of ['before', 'after']) {
    while (reply.value().tag !== 'Ready' || reply.value().value !== expected) {
      assert.equal(socket.readyState, WebSocket.OPEN);
      assert.ok(Date.now() < deadline, 'waiting for ' + expected);
      await delay(10);
    }
    if (expected === 'before') {
      const file = 'app/main.hirsel';
      const original = readFileSync(file, 'utf8');
      writeFileSync(file, original.replace('"before"', '"after"'));
    }
  }
  assert.equal(socket.readyState, WebSocket.OPEN);
} finally {
  await place.close();
}
"#,
    );
    super::place_starter::checked_beside(
        std::process::Command::new(place_starter::input("HIRSEL_PLACE_TEST_NODE"))
            .arg("empty.mjs")
            .arg(format!("http://{public}"))
            .current_dir(law.dir.path()),
        Some(&control),
    );
    control.wait_for("serving generation 2, activation");
    assert_eq!(activations(&control.log()), [first, first + 1]);
    let log = control.stop();
    assert!(!log.contains(UNCERTAIN), "{log}");
    assert!(!log.contains("installed activation"), "{log}");
    assert!(!log.contains("restarting because"), "{log}");

    for (label, action, detail) in [
        (
            "stage-stale",
            Action::StaleActivation,
            "the stage reported another activation",
        ),
        (
            "stage-foreign",
            Action::ForeignRelease,
            "the Place reported another release",
        ),
    ] {
        let mut live = fault(label, action);
        let serving = activations(&live.log())[0];
        edit(label);
        assert_eq!(live.receipt(), None);
        live.controller.as_ref().unwrap().resume().unwrap();
        live.wait_for(UNCERTAIN);
        // The stage's one install serves again; a second Stage would install another.
        served(&mut live, 2);
        let log = live.stop();
        assert!(log.contains(detail), "{log}");
        assert_eq!(activations(&log), [serving, serving + 1], "{log}");
        assert!(state()[2]["pending"].is_null());
    }

    let mut lost = fault("stage-lost", Action::ForeignRelease);
    edit("lost");
    assert_eq!(lost.receipt(), None);
    let paused = state();
    let (old, new) = (&paused[2]["active"], &paused[2]["pending"]["new"]);
    assert!(paused[2]["pending"]["installed"].is_null());
    fs::remove_file(image(new)).unwrap();
    let retained = image(old);
    fs::remove_file(&retained).unwrap();
    fs::write(&retained, b"not a Place").unwrap();
    lost.controller.as_ref().unwrap().resume().unwrap();
    lost.wait_for("hirsel dev: recovery pending");
    let log = lost.stop();
    assert!(log.contains(UNCERTAIN), "{log}");
    assert!(log.contains("; OLD: "), "{log}");
    assert_eq!(activations(&log).len(), 1, "{log}");
    let pending = &state()[2]["pending"];
    assert_eq!(pending["new"], *new);
    assert!(pending["installed"].is_null());
}
