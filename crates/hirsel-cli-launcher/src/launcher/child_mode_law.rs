#[test]
fn child_mode_authority() {
    // Darwin can report inode zero for the first Unix socket it stats. Check each
    // stream's family and peer.
    let serving_sockets = r#"
python3 -c '
import socket, os
from pathlib import Path
if os.environ.get("HIRSEL_HUB_BINDINGS") == "16":
    Path("hub-bindings").write_bytes(os.fdopen(16, "rb").read())
endpoint = socket.socket(fileno=4)
assert endpoint.family == socket.AF_UNIX
endpoint.getpeername()
print("connected Unix endpoint")
front = socket.socket(fileno=7)
assert front.family == socket.AF_UNIX and front.type == socket.SOCK_STREAM
front.getpeername()
front.sendall(b"place ready")
print("connected Front stream")
' >> "$out" 2>&1
"#;
    let prepare_socket = r#"
python3 -c '
import socket, struct
from pathlib import Path
endpoint = socket.socket(fileno=4)
assert endpoint.family == socket.AF_UNIX
endpoint.getpeername()
endpoint.sendall(Path("rows-ready").read_bytes())
length = endpoint.recv(4, socket.MSG_WAITALL)
command = length + endpoint.recv(struct.unpack("<I", length)[0], socket.MSG_WAITALL)
assert command == Path("row-command").read_bytes()
endpoint.sendall(Path("row-answer").read_bytes())
print("connected prepare endpoint")
' >> "$out" 2>&1
"#;
    let report = |name: &str| {
        let sockets = match name {
            "serving" => serving_sockets,
            "prepare" => prepare_socket,
            _ => "",
        };
        format!(
            "out=\"$PWD/fds-{name}\"; : > \"$out\"\nfor n in 3 4 5 6 7 8 9; do {}; done\n{sockets}\nif [ \"${{HIRSEL_RETENTION-unset}}\" = 15 ]; then python3 -c 'import os, sys; sys.stdout.buffer.write(os.fdopen(15, \"rb\").read())' > \"$PWD/retention-{name}\"; fi\necho \"args $* worker=${{HIRSEL_LAUNCH_COMPILER-unset}}\" >> \"$out\"",
            crate::host::fixtures::FD_REPORT
        )
    };
    let scripts = [
        format!("{}\n{SLEEP}", report("serving")),
        format!("{}\nprintf described", report("describe")),
        format!("{}\ncat", report("preview")),
        report("prepare"),
        report("install"),
    ];
    let scripts: Vec<&str> = scripts.iter().map(String::as_str).collect();
    let mut rig = rig(&scripts);
    rig.launcher.objects.images.compiler = Some(4);
    let work = rig.work();
    rig.bind();
    rig.launcher
        .listen(UnixListener::bind(work.join("control")).unwrap())
        .unwrap();
    let control = crate::host::fixtures::fd_report(rig.launcher.control_fd().unwrap());
    let held = |name: &str| -> Vec<String> {
        fs::read_to_string(work.join(format!("fds-{name}")))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    };

    let answer_before_end = |events: &[Event], child: Child, answer: Vec<u8>| {
        let end = events
            .iter()
            .position(|event| matches!(event, Event::Ended(id, _) if id == &child))
            .unwrap();
        assert!(
            events[..end].contains(&Event::Answered(child, answer)),
            "{events:?}"
        );
    };
    let seat = Seat {
        endpoint: "http://127.0.0.1:9001".into(),
        region: "us-east-1".into(),
        bucket: "fleet".into(),
        prefix: "place/41/".into(),
    };
    rig.launcher.supervisor.bucket = Some(super::seat::Credentials::Local {
        broker: None,
        root: Seat {
            prefix: String::new(),
            ..seat.clone()
        },
        material: br#"{"AccessKeyId":"INSPECT","SecretAccessKey":"test-worker"}"#
            .to_vec()
            .into(),
    });
    let seated = |image, mode| {
        let Request::Start(mut start) = launch(image, mode) else {
            unreachable!()
        };
        start.seat = Some((seat.clone(), "acme".into()));
        Request::Start(start)
    };
    let describing = role(Role::Describe(attempt(1)));
    rig.launcher.handle(seated(1, Mode::Describe(attempt(1))));
    let events = rig.until(|e| ended(e, &describing));
    answer_before_end(&events, describing, b"described".to_vec());
    let previewing = role(Role::Preview(attempt(2)));
    let old = b"old entries".to_vec();
    rig.launcher
        .handle(seated(2, Mode::Preview(attempt(2), old.clone())));
    let events = rig.until(|e| ended(e, &previewing));
    answer_before_end(&events, previewing, old);
    let preparing = role(Role::Prepare(attempt(3)));
    let ready = HostReply::Rows(vec![1]);
    let command = HostCommand::Rows(vec![2]);
    let completed = HostReply::Rows(vec![3]);
    for (name, value) in [("rows-ready", &ready), ("row-answer", &completed)] {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, value).unwrap();
        fs::write(work.join(name), bytes).unwrap();
    }
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &command).unwrap();
    fs::write(work.join("row-command"), bytes).unwrap();
    let prepare = Mode::Prepare(attempt(3), "export-1".into(), vec![0xf0]);
    rig.launcher.handle(seated(3, prepare));
    rig.until(|events| events.contains(&Event::Placed(preparing.clone(), ready.clone())));
    rig.launcher
        .handle(Request::Command(preparing.clone(), command));
    let events = rig.until(|e| ended(e, &preparing));
    assert!(events.contains(&Event::Placed(preparing.clone(), completed)));
    let lines = held("prepare");
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("4 socket:["));
    assert_eq!(lines[1], "connected prepare endpoint");
    let scratch = rig.launcher.scratch_of(&group());
    for name in ["describe", "preview"] {
        let report = format!("fds-{name}");
        assert!(
            !work.join(&report).exists(),
            "{name} ran in the group directory"
        );
        let lines: Vec<String> = fs::read_to_string(scratch.join(&report))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert!(
            lines.len() == 1 && lines[0].starts_with("args "),
            "{name}: {lines:?}"
        );
    }
    let export = rig.launcher.scratch_of(&group()).join("export-1");
    let attempt_hex = "03".to_owned() + &"00".repeat(7) + "03" + &"00".repeat(7);
    let image_hex = "03".repeat(32);
    assert!(lines[2].ends_with(&format!(
        "--hirsel-prepare {} {attempt_hex} {image_hex} f0 worker=unset",
        export.display()
    )));

    let install = Mode::Install(1, InstallKind::Genesis, Vec::new());
    let forwarding = |image, mode| {
        let Request::Start(mut launch) = launch(image, mode) else {
            unreachable!()
        };
        launch.args = vec!["app".into()];
        Request::Start(launch)
    };
    rig.launcher.handle(forwarding(4, install));
    rig.until(|events| ended(events, &role(Role::Install(1))));
    assert_eq!(
        held("install"),
        [format!(
            "args --hirsel-n-place=65536 --hirsel-install-child=0 app worker={}",
            hirsel_host_tools::compiler_executable().unwrap().display()
        )]
    );
    use super::session::{HorizonPolicy, SignedHorizonPolicy};
    let horizon = [9, 0]
        .into_iter()
        .enumerate()
        .map(|(i, days)| {
            let revision = i as u64 + 1;
            SignedHorizonPolicy {
                policy: HorizonPolicy {
                    request: revision + 10,
                    fleet: vec![0xa0; 32],
                    scope: b"class/x".to_vec(),
                    revision,
                    days,
                    committed_at_ms: revision + 100,
                },
                signature: vec![days as u8; 64],
            }
        })
        .collect::<Vec<_>>();
    let delivery = |recipe: u8| {
        let mut want = 2u32.to_le_bytes().to_vec();
        for (revision, days) in [(1u64, 9u32), (2, 0)] {
            want.extend((revision + 10).to_le_bytes());
            want.extend(32u32.to_le_bytes());
            want.extend([0xa0; 32]);
            want.extend(7u32.to_le_bytes());
            want.extend(b"class/x");
            want.extend(revision.to_le_bytes());
            want.extend(days.to_le_bytes());
            want.extend((revision + 100).to_le_bytes());
            want.extend(64u32.to_le_bytes());
            want.extend([days as u8; 64]);
        }
        want.extend(1u32.to_le_bytes());
        want.extend(32u32.to_le_bytes());
        want.extend([recipe; 32]);
        want.extend([0; 32]);
        want
    };
    assert!(!work.join("retention-install").exists());
    rig.launcher.handle(forwarding(
        4,
        Mode::Install(
            2,
            InstallKind::Class {
                activation: 5,
                store: (11, 12),
                binding: vec![7; 32],
                candidate: vec![8; 32],
                horizon: horizon.clone(),
                recipe: Some([4; 32]),
            },
            Vec::new(),
        ),
    ));
    rig.until(|events| ended(events, &role(Role::Install(2))));
    assert_eq!(
        fs::read(work.join("retention-install")).unwrap(),
        delivery(4)
    );
    let mut selected = serve(5, None);
    let bindings = b"installed Hub descriptor";
    selected.hub_bindings = bindings.to_vec();
    selected.horizon = horizon;
    selected.recipe = Some([1; 32]);
    let Request::Start(mut recorded) = forwarding(0, Mode::Serving(9, selected.clone())) else {
        unreachable!()
    };
    recorded.recording = Some(Recording {
        id: vec![1; 16],
        capture: None,
    });
    assert_eq!(
        rig.ask(Request::Start(recorded)),
        [Event::Refused(
            serving(9),
            Refusal::Image("recording a Hub with installed calls is unsupported".into())
        )]
    );
    rig.ask(forwarding(0, Mode::Serving(1, selected)));
    let end = Instant::now() + Duration::from_secs(10);
    while !fs::read_to_string(work.join("fds-serving")).is_ok_and(|s| s.contains("args")) {
        assert!(Instant::now() < end);
        rig.launcher.turn(Duration::from_millis(20)).unwrap();
    }
    assert_eq!(fs::read(work.join("hub-bindings")).unwrap(), bindings);
    let lines = held("serving");
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(lines[0].starts_with("4 socket:[") && lines[1].starts_with("7 socket:["));
    assert_eq!(lines[2], "connected Unix endpoint", "control {control}");
    assert_eq!(lines[3], "connected Front stream");
    assert!(lines[4].starts_with("args --hirsel-wake --hirsel-generation=1 --hirsel-idle=250 "));
    assert!(lines[4].ends_with("--hirsel-activation=5 app worker=unset"));
    assert_eq!(
        fs::read(work.join("retention-serving")).unwrap(),
        [0u32.to_le_bytes().to_vec(), delivery(1)].concat()
    );
    rig.ask(Request::Hello);
    for (child, table) in [(serving(1), bindings.as_slice()), (serving(2), &[])] {
        assert_eq!(
            rig.ask(Request::ReadHubBindings(child.clone())),
            [Event::InstalledHubBindings(child, table.to_vec())]
        );
    }
    rig.launcher.handle(Request::Kill(serving(1)));
    rig.until(|e| ended(e, &serving(1)));
}
