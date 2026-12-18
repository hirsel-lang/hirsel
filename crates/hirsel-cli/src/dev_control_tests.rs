use super::*;
use crate::launcher::{
    dev::DevEndpoint,
    session::{
        DeskAsker, DeskBoundary, DeskNote, DeskTarget, HostCommand, HostReply, Wire, write_frame,
    },
};

#[test]
fn first_child_startup_failure_survives_restart_in_json_and_text() {
    use crate::launcher::{
        dev::{ClassChild, StartupCause},
        session::{Child, Group, Role, Status},
    };
    let dir = tempfile::tempdir().unwrap();
    let state = State::new(None, json!({}));
    let _server = Server::start(dir.path(), state.clone()).unwrap();
    let path = socket_path(dir.path()).unwrap();
    let edit = "a".repeat(64);
    state.begin(edit.clone()).unwrap();
    state.finish(Outcome::Activated, None);
    assert!(
        query(&path, b"status")
            .unwrap()
            .unwrap()
            .get("first_child_startup_failure")
            .is_none()
    );
    let child = |generation| Child {
        group: Group {
            name: "worker".into(),
            incarnation: 4,
        },
        role: Role::Serving(generation),
    };
    let first = ClassChild::Ended {
        child: child(1),
        status: Status::Code(1),
        startup_cause: Some(StartupCause::refused(
            "OpeningShare: executable root grant: 80 bytes requested, 64 available; raise build.root_limit to at least 144 bytes",
        )),
        end_reason: None,
    };
    let expected = json!({"event":"child","phase":"ended","key":"worker","incarnation":4,
        "generation":"1", "status":"Code(1)","startup_cause":{"source":"control",
        "code":"OpeningShare","grant":"ExecutableRoot","requested":80,"available":64,"minimum":144}});
    assert_eq!(child_payload(&first), expected);
    state.first_failure.set(first).unwrap();
    let explicit = StartupCause::refused(
        "OpeningShare: Place Store grant: 80 bytes requested, 64 available; raise the Store opening share to at least 80 bytes",
    );
    assert_eq!(
        json!(explicit),
        json!({"source":"control","code":"OpeningShare","grant":"StoreShare","requested":80,"available":64,"minimum":80})
    );
    let legacy = StartupCause::refused("Full(OpeningShare(requested: 80, available: 64))");
    assert_eq!(
        json!(legacy),
        json!({"source":"control","code":"OpeningShare","requested":80,"available":64})
    );
    let later = ClassChild::Ended {
        child: child(2),
        status: Status::Code(1),
        startup_cause: Some(StartupCause::refused(&"secret".repeat(4096))),
        end_reason: Some("Start(StopLost)"),
    };
    assert_eq!(child_payload(&later)["end_reason"], "Start(StopLost)");
    assert_eq!(
        child_payload(&later)["startup_cause"]["code"],
        "OpenRefused"
    );
    assert!(!child_payload(&later).to_string().contains("secret"));
    assert!(state.first_failure.set(later).is_err());
    state.active(Some(json!({"generation":"2"})));
    for request in [b"status".as_slice(), edit.as_bytes()] {
        let reply = query(&path, request).unwrap().unwrap();
        assert_eq!(reply["first_child_startup_failure"], expected);
        assert!(reply["cause"].is_null());
        assert!(reply.get("crashes").is_none());
        let mut env = Envelope::read("dev");
        env.set_result(reply);
        present_edit_diagnostic(&mut env);
        assert_eq!(
            env.text,
            [format!("first child startup failure {expected}")]
        );
    }
}

#[test]
fn serving_crash_survives_reopen_in_status_and_wait() {
    let dir = tempfile::tempdir().unwrap();
    let state = State::new(None, json!({}));
    let _server = Server::start(dir.path(), state.clone()).unwrap();
    let path = socket_path(dir.path()).unwrap();
    let edit = "a".repeat(64);
    let active = json!({"generation":"1"});
    state.begin(edit.clone()).unwrap();
    state.active(Some(active.clone()));
    state.finish(Outcome::Activated, None);
    assert!(
        query(&path, b"status")
            .unwrap()
            .unwrap()
            .get("crashes")
            .is_none()
    );
    state.active(None);
    let first = "place: store: Io(Closed): an I/O error in the store directory";
    state.crashed(1, "Code(1)".to_owned(), Some(first.to_owned()));
    state.active(Some(json!({"generation":"2"})));
    state.active(None);
    state.crashed(2, "Code(1)".to_owned(), None);
    state.active(Some(active.clone()));
    for request in [b"status".as_slice(), edit.as_bytes()] {
        let reply = query(&path, request).unwrap().unwrap();
        assert_eq!(reply["active"], active);
        assert_eq!(reply["state"], "Activated");
        assert!(reply["cause"].is_null());
        let crashes = &reply["crashes"];
        assert_eq!(crashes["count"], "2");
        assert_eq!(crashes["first"]["generation"], "1");
        assert_eq!(crashes["first"]["store_error"], first);
        assert_eq!(crashes["last"]["generation"], "2");
        assert!(crashes["last"].get("store_error").is_none());
        let mut env = Envelope::read("dev");
        env.set_result(reply);
        present_edit_diagnostic(&mut env);
        assert!(
            env.text
                .iter()
                .any(|line| line.contains(&format!("{first:?}")))
        );
    }
}

#[test]
fn selected_receipt_retains_first_cause_across_newer_saves() {
    let dir = tempfile::tempdir().unwrap();
    let state = State::new(None, json!({}));
    let _server = Server::start(dir.path(), state.clone()).unwrap();
    let path = socket_path(dir.path()).unwrap();
    let rejected = "a".repeat(64);
    let superseded = "b".repeat(64);
    let repaired = "c".repeat(64);
    let active = json!({"generation":"1"});
    state.active(Some(active.clone()));
    state.begin(rejected.clone()).unwrap();
    state.generation(2);
    state.failed(Cause::InstallRefused {
        reason: InstallRefusal::Predecessor(vec![65; MESSAGE_BYTES as usize]),
    });
    state.failed(Cause::Failure {
        summary: "recovery failed",
    });
    state.finish(Outcome::Failed, None);
    state.begin(superseded.clone()).unwrap();
    state.finish(Outcome::Superseded, None);
    state.begin(repaired.clone()).unwrap();
    state.active(Some(json!({"generation":"3"})));
    state.finish(Outcome::Activated, Some(active.clone()));

    let latest = query(&path, b"status").unwrap().unwrap();
    assert_eq!(latest["attempted"]["edit"], repaired);
    assert_eq!(latest["state"], "Activated");
    assert!(latest["cause"].is_null());
    let skipped = query(&path, superseded.as_bytes()).unwrap().unwrap();
    assert_eq!(skipped["state"], "Superseded");
    assert!(skipped["cause"].is_null());
    let failed = query(&path, rejected.as_bytes()).unwrap().unwrap();
    assert_eq!(failed["active"], active);
    assert_eq!(failed["attempted"]["generation"], "2");
    assert_eq!(
        failed["cause"],
        json!({"kind":"InstallRefused","reason":"Predecessor"})
    );
}

/// A failed install that reopens the previous generation keeps the edit's
/// failure and names both the attempted and the actually serving image, so a
/// waiter can never read the predecessor as the activated edit.
#[test]
fn failed_receipt_names_attempted_and_serving_images() {
    let state = State::new(None, json!({}));
    let edit = "d".repeat(64);
    let serving = json!({"generation":"4","release":"0a".repeat(32)});
    state.active(Some(serving.clone()));
    state.begin(edit.clone()).unwrap();
    // A recovered pending generation failed; the edit's own attempt replaces it.
    state.generation(3);
    state.failed(Cause::Failure {
        summary: "migration failed; OLD reopened",
    });
    state.generation(5);
    state.release([0x0b; 32]);
    state.failed(Cause::Failure {
        summary: "install outcome uncertain",
    });
    let (receipt, refusal) = state.finish(Outcome::Failed, None);
    assert_eq!(receipt["state"], "Failed");
    assert_eq!(
        receipt["attempted"],
        json!({"edit":edit,"sequence":"1","generation":"5","release":"0b".repeat(32)})
    );
    assert_eq!(receipt["active"], serving);
    assert_eq!(
        receipt["cause"],
        json!({"kind":"Failure","summary":"install outcome uncertain"})
    );
    assert!(refusal.is_some());
}

pub(super) fn read_test_frame(stream: &mut UnixStream) -> Vec<u8> {
    let mut header = [0u8; 4];
    stream.read_exact(&mut header).unwrap();
    let size = u32::from_le_bytes(header) as usize;
    let mut body = vec![0u8; size];
    stream.read_exact(&mut body).unwrap();
    body
}

#[test]
fn host_command_desk_timeline_and_at_round_trip() {
    for cmd in [
        HostCommand::History(1, DeskAsker::Operator, vec![1; 65]),
        HostCommand::DeskAt(
            7,
            DeskAsker::Operator,
            0,
            DeskTarget::Latest,
            b"cat".to_vec(),
        ),
        HostCommand::DeskAt(
            8,
            DeskAsker::Operator,
            42,
            DeskTarget::Version(0, 19),
            b"page".to_vec(),
        ),
        HostCommand::DeskAt(
            9,
            DeskAsker::Caller(2, b"sub".to_vec()),
            0,
            DeskTarget::At(0, 1_700_000_000_000),
            b"stats".to_vec(),
        ),
        HostCommand::DeskAt(
            10,
            DeskAsker::Operator,
            0,
            DeskTarget::Diff(DeskBoundary::Version(0, 4), DeskBoundary::Version(0, 5)),
            b"cat".to_vec(),
        ),
        HostCommand::DeskAt(
            11,
            DeskAsker::Operator,
            0,
            DeskTarget::DiffLast,
            b"cat".to_vec(),
        ),
        HostCommand::DeskAt(
            12,
            DeskAsker::Operator,
            99,
            DeskTarget::DiffBase,
            b"get".to_vec(),
        ),
        HostCommand::EventMeta(1, DeskAsker::Operator, 2, 3),
    ] {
        let encoded = cmd.encode();
        let decoded = HostCommand::decode(&encoded).unwrap();
        assert_eq!(decoded, cmd);
    }

    let event_meta_cmd = HostCommand::EventMeta(1, DeskAsker::Operator, 2, 3).encode();
    assert_eq!(
        event_meta_cmd,
        [
            0x1eu8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
            0, 0, 0, 0, 0,
        ]
    );
    let event_meta_reply = HostReply::EventMeta(7, vec![0xab]).encode();
    assert_eq!(
        event_meta_reply,
        [0x26u8, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0xab]
    );
    assert_eq!(
        HostReply::decode(&event_meta_reply).unwrap(),
        HostReply::EventMeta(7, vec![0xab])
    );

    let mut valid_meta = Vec::new();
    valid_meta.extend_from_slice(&0u32.to_le_bytes()); // MetaRead
    valid_meta.extend_from_slice(&42u64.to_le_bytes()); // activation
    valid_meta.extend_from_slice(&1u32.to_le_bytes()); // 1 writer
    valid_meta.extend_from_slice(&2u32.to_le_bytes());
    valid_meta.extend_from_slice(b"w1");
    valid_meta.extend_from_slice(&0u32.to_le_bytes()); // number
    valid_meta.extend_from_slice(&0u32.to_le_bytes()); // Recovered
    valid_meta.extend_from_slice(&1u32.to_le_bytes()); // count
    valid_meta.extend_from_slice(&32768u64.to_le_bytes()); // byte_count
    valid_meta.extend_from_slice(&1u32.to_le_bytes()); // 1 feed
    valid_meta.extend_from_slice(&2u32.to_le_bytes());
    valid_meta.extend_from_slice(b"f1");
    valid_meta.extend_from_slice(&1u32.to_le_bytes()); // number
    valid_meta.extend_from_slice(&2u32.to_le_bytes());
    valid_meta.extend_from_slice(b"s1");
    assert_eq!(
        super::calls_control::validate_event_meta_reply(&valid_meta),
        Ok(42)
    );

    let mut trailing = valid_meta.clone();
    trailing.push(0);
    assert!(super::calls_control::validate_event_meta_reply(&trailing).is_err());
    assert!(super::calls_control::validate_event_meta_reply(&[]).is_err());

    let denied = [1u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
    assert!(
        super::calls_control::validate_event_meta_reply(&denied)
            .unwrap_err()
            .contains("denied")
    );
    let mut cutover = [1u32.to_le_bytes(), 1u32.to_le_bytes()].concat();
    cutover.extend_from_slice(&9u64.to_le_bytes());
    assert!(
        super::calls_control::validate_event_meta_reply(&cutover)
            .unwrap_err()
            .contains("cutover")
    );
    let mut cap = [1u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
    cap.extend_from_slice(&200u64.to_le_bytes());
    cap.extend_from_slice(&100u64.to_le_bytes());
    assert!(
        super::calls_control::validate_event_meta_reply(&cap)
            .unwrap_err()
            .contains("exceeds limit")
    );
    let busy = [1u32.to_le_bytes(), 3u32.to_le_bytes()].concat();
    assert!(
        super::calls_control::validate_event_meta_reply(&busy)
            .unwrap_err()
            .contains("busy")
    );
}

#[test]
fn dev_control_desk_ingress_relays_frames_and_refuses_when_idle() {
    let dir = tempfile::tempdir().unwrap();
    let state = State::new(None, json!({}));
    let _server = Server::start(dir.path(), state.clone()).unwrap();
    let path = dir.path().to_str().unwrap();

    let err = desk_exchange(path, 0, DeskTarget::Latest, b"ping").unwrap_err();
    assert_eq!(err.1, 1);
    assert!(err.0.contains("Conflict"), "unexpected error: {}", err.0);

    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let endpoint = Arc::new(Mutex::new(Some(DevEndpoint::new(ours).unwrap())));
    state.set_desk(Some(DeskEndpoint::Dedicated(endpoint)));

    let responder = thread::spawn(move || {
        for _ in 0..2 {
            let raw = read_test_frame(&mut theirs);
            let HostCommand::DeskAt(ask, asker, pin, target, frame) =
                HostCommand::decode(&raw).unwrap()
            else {
                panic!("expected DeskAt");
            };
            assert_eq!(asker, DeskAsker::Operator);
            assert_eq!(target, DeskTarget::Latest);
            let out_pin = if pin == 0 { 99 } else { pin };
            let reply = HostReply::Desk(
                ask,
                out_pin,
                [b"reply:".as_slice(), frame.as_slice()].concat(),
                DeskNote {
                    collection: "items".into(),
                    plan: 1,
                    rows: 1,
                    read_bytes: 10,
                    refused: false,
                },
            );
            write_frame(&mut theirs, &reply).unwrap();
        }
    });

    let (pin, reply1) = desk_exchange(path, 0, DeskTarget::Latest, b"p1").unwrap();
    assert_eq!(pin, 99);
    assert_eq!(reply1, b"reply:p1");

    let (pin2, reply2) = desk_exchange(path, pin, DeskTarget::Latest, b"p2").unwrap();
    assert_eq!(pin2, 99);
    assert_eq!(reply2, b"reply:p2");

    let no_window = b"\x06\0\0\0\x03\0\0\0\x08\0\0\0NoWindow";
    for target in [
        DeskTarget::Version(0, 5),
        DeskTarget::At(0, 1),
        DeskTarget::Diff(DeskBoundary::Version(0, 4), DeskBoundary::Latest),
        DeskTarget::DiffLast,
        DeskTarget::DiffBase,
    ] {
        let (answered, reply) = desk_exchange(path, pin, target, b"old").unwrap();
        assert_eq!((answered, reply.as_slice()), (0, no_window.as_slice()));
    }

    responder.join().unwrap();
    state.set_desk(None);
}

#[test]
fn dev_timeline_bytes_setting_resolves_defaults_and_overrides() {
    use crate::launch_settings::{Assignments, DEV_DESK_TIMELINE_BYTES, DevTiming};
    let mut empty = Assignments::default();
    let default = DevTiming::resolve(&mut empty, None).unwrap();
    assert_eq!(default.desk_timeline_bytes, 16 << 20);

    let mut custom = Assignments::default();
    custom
        .insert(&format!("{}=8192", DEV_DESK_TIMELINE_BYTES.key))
        .unwrap();
    let resolved = DevTiming::resolve(&mut custom, None).unwrap();
    assert_eq!(resolved.desk_timeline_bytes, 8192);

    let mut zero = Assignments::default();
    zero.insert(&format!("{}=0", DEV_DESK_TIMELINE_BYTES.key))
        .unwrap();
    assert_eq!(
        DevTiming::resolve(&mut zero, None)
            .unwrap()
            .desk_timeline_bytes,
        0
    );
}

/// Answers one eval exchange from a scripted dev session: reads the request
/// through the client's half-close, writes `reply`, then holds the connection
/// open (`hold`) or closes it.
fn scripted_eval(reply: &'static [u8], hold: bool) -> Result<crate::eval::EvalWireReply, String> {
    let (client, mut session) = UnixStream::pair().unwrap();
    let (done, wait_done) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let mut request = Vec::new();
        session.read_to_end(&mut request).unwrap();
        assert!(request.starts_with(eval_control::EVAL_PREFIX));
        session.write_all(reply).unwrap();
        if hold {
            let _ = wait_done.recv();
        }
    });
    let req = crate::eval::EvalWireRequest::default();
    let answer = eval_control::exchange(client, &req, std::time::Duration::from_millis(50));
    drop(done);
    server.join().unwrap();
    answer
}

/// A reply deadline is reported as one, never as the raw `EAGAIN` the socket
/// returns; a partial or cut reply says how much arrived; an evaluator limit
/// refusal is a reply, not a transport failure.
#[test]
fn dev_eval_exchange_separates_deadline_partial_and_refusal() {
    let silent = scripted_eval(b"", true).unwrap_err();
    assert!(
        silent.contains("did not finish answering within 50ms") && !silent.contains("os error"),
        "{silent}"
    );
    let stalled = scripted_eval(b"{\"exit_code\":", true).unwrap_err();
    assert!(
        stalled.contains("within 50ms (13 bytes of a partial reply arrived)"),
        "{stalled}"
    );
    let cut = scripted_eval(b"{\"exit_code\":", false).unwrap_err();
    assert_eq!(
        cut,
        "dev session closed the eval connection after 13 bytes of a partial reply"
    );
    let refusal = br#"{"exit_code":1,"receipt":{"status":"refused","cap":"rows","steps":9,"peak_bytes":0,"rows_read":512,"bytes_read":0,"exchanges":1,"check_ms":0.0,"eval_ms":0.0,"warm":true}}"#;
    let refused = scripted_eval(refusal, false).unwrap();
    assert_eq!(refused.receipt.cap.as_deref(), Some("rows"));
    assert_eq!(refused.receipt.rows_read, 512);
}

/// A request thread that cannot be spawned gives its concurrency slot back
/// and is refused, instead of leaking the slot until every eval is refused.
#[test]
fn dev_request_slot_is_released_when_its_thread_cannot_spawn() {
    static ACTIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    for _ in 0..3 {
        // No address space holds a 128 TiB stack, so `pthread_create` fails.
        let unspawnable = std::thread::Builder::new().stack_size(1 << 47);
        let why =
            eval_control::spawn_admitted_on(unspawnable, &ACTIVE, 1, "eval", || {}).unwrap_err();
        assert!(
            why.starts_with("the dev session could not start a thread for the eval: "),
            "{why}"
        );
        assert_eq!(ACTIVE.load(std::sync::atomic::Ordering::Relaxed), 0);
    }
}
