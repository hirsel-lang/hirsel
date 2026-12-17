use super::super::{ReplayWireRequest, State, execute_replay, project_edit_stamp, write_replay};
use super::*;
use crate::launcher::{
    dev::{DeskEndpoint, DevEndpoint},
    session::{DeskAsker, HostCommand, HostReply, Wire, write_frame},
};
use crate::request::launch::dev::{
    calls::CallRing,
    history::{DevHistory, Frame, History, Ledger, Source},
    history_tests::{outbox, single_of},
};
use serde_json::{Value, json};
use std::{fs, os::unix::net::UnixStream, thread, time::Instant};

fn capture(ledger: &DevHistory, history: &History, serial: u64) {
    let store = (1, 2);
    let source = Source {
        scope: ledger.scope("app", store).unwrap(),
        store,
        open: 1,
    };
    let data = outbox(&[(
        serial,
        0,
        single_of(store, serial + 4, 1000 * serial, vec![(b"k", vec![10])]),
    )]);
    ledger.frame(
        source,
        Frame {
            first: serial,
            last: serial,
            total: data.len() as u64,
            offset: 0,
            data: &data,
        },
        history.budget(),
    );
}

fn call() -> CallRecord {
    serde_json::from_value(json!({
        "seq":1, "entry_path":"local/app@1/main/read", "entry_kind":"Transact", "args_hex":"01",
        "caller_issuer":1, "caller_subject_hex":"aa", "outcome_tag":"Returned",
        "duration_ns":1, "recorded_at_ms":1
    }))
    .unwrap()
}

#[test]
fn overlapping_latest_readers_share_only_the_pending_evaluation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("hirsel.hcfg"), r#"pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])"#).unwrap();
    let source = path.join("main.hirsel");
    fs::write(&source, "pub fn read() -> u64 { 10u64 }").unwrap();
    let mut state = State::new(None, json!({}));
    let (ledger, history) = DevHistory::start(1 << 20, "app").unwrap();
    capture(&ledger, &history, 1);
    state.set_history(ledger.clone());
    let mut ring = CallRing::in_memory();
    let record = call();
    assert_eq!(ring.record(record.clone()), record.seq);
    state.set_calls(Arc::new(Mutex::new(ring)));
    let req = ReplayWireRequest {
        selector: "last".into(),
        project: path.to_str().unwrap().into(),
        latest: true,
    };
    let answer = |value: &str| EvalWireReply {
        value: Some(value.into()),
        ..Default::default()
    };
    let (ours, mut peer) = UnixStream::pair().unwrap();
    state.set_desk(Some(DeskEndpoint::Dedicated(Arc::new(Mutex::new(Some(
        DevEndpoint::new(ours).unwrap(),
    ))))));
    let responder = thread::spawn(move || {
        for expected in [0, 42] {
            let frame = super::super::super::tests::read_test_frame(&mut peer);
            let HostCommand::EventMeta(ask, DeskAsker::Operator, want, _) =
                HostCommand::decode(&frame).unwrap()
            else {
                panic!("expected event metadata request")
            };
            assert_eq!(want, expected);
            let mut metadata = vec![0; 20];
            metadata[4..12].copy_from_slice(&42u64.to_le_bytes());
            write_frame(&mut peer, &HostReply::EventMeta(ask, metadata)).unwrap();
        }
    });
    let mut waiting = None;
    let reply = execute_replay(&state, &req, |input| {
        let replay = input.replay.unwrap();
        let first = replay.history.unwrap().token;
        let meta = replay.event_meta_hex.unwrap();
        let other = Arc::new(ledger.lease_latest(Instant::now()).unwrap());
        assert_ne!(other.token(), first);
        let (stamp, complete) = project_edit_stamp(path);
        assert!(complete);
        // A second client arrives while the serial compiler is occupied.
        waiting = Some(
            state
                .replays
                .join(&other, &record, &req.project, &stamp, Some(&meta)),
        );
        answer("Ok(10)")
    });
    state.set_desk(None);
    responder.join().unwrap();
    let second = waiting
        .unwrap()
        .evaluate(|| panic!("queued a second compiler check"));
    assert_eq!(second.value, reply.new_value);
    let mut json_line = vec![];
    write_replay(&reply, true, &mut json_line).unwrap();
    let parsed: Value = serde_json::from_slice(&json_line).unwrap();
    assert_eq!(parsed["effective_head"], 5);
    assert_eq!(parsed["new_value"], "Ok(10)");
    let mut text = vec![];
    write_replay(&reply, false, &mut text).unwrap();
    let first = std::str::from_utf8(&text).unwrap().lines().next().unwrap();
    assert!(
        first.contains("requested - effective v5 (latest)") && first.contains("Ok(10)"),
        "{first}"
    );

    let stale = execute_replay(&state, &req, |_| {
        fs::write(&source, "pub fn read() -> u64 { 11u64 }").unwrap();
        answer("Ok(10)")
    });
    assert!(stale.refused.unwrap().contains("source changed"));
    assert!(stale.new_value.is_none());
    let reset = execute_replay(&state, &req, |_| {
        ledger.rotate();
        answer("Ok(11)")
    });
    assert!(reset.refused.unwrap().contains("restored or reset"));
    assert!(reset.new_value.is_none());
}

#[test]
fn changed_replay_inputs_and_completed_work_cannot_join() {
    let (ledger, history) = DevHistory::start(1 << 20, "app").unwrap();
    capture(&ledger, &history, 1);
    let active = Replays::default();
    let lease = Arc::new(ledger.lease_latest(Instant::now()).unwrap());
    let record = call();
    let join =
        |lease, record, project, edit, meta| active.join(lease, record, project, edit, Some(meta));
    let first = join(&lease, &record, "app", "A", "v1");
    let mut other = record.clone();
    other.caller_subject_hex = "bb".into();
    capture(&ledger, &history, 2);
    let latest = Arc::new(ledger.lease_latest(Instant::now()).unwrap());
    assert_eq!(latest.image().head(), 6);
    for different in [
        join(&latest, &record, "app", "A", "v1"),
        join(&lease, &other, "app", "A", "v1"),
        join(&lease, &record, "other", "A", "v1"),
        join(&lease, &record, "app", "B", "v1"),
        join(&lease, &record, "app", "A", "v2"),
    ] {
        assert!(!Arc::ptr_eq(&first, &different));
    }
    let refused = first
        .clone()
        .evaluate(|| EvalWireReply::error_reply(1, "denied", "EVAL"));
    assert_eq!(refused.exit_code, 1);
    let again = join(&lease, &record, "app", "A", "v1");
    assert!(!Arc::ptr_eq(&first, &again));
    assert_eq!(again.evaluate(EvalWireReply::default).exit_code, 0);
}
