use super::*;
use crate::{GrantSettings, grant::Reply};
use std::sync::{Arc, Barrier, atomic::Ordering};

fn grant(caps: CheckLibraryCaps) -> Designation {
    let mut settings = GrantSettings::read(None, &[], 2 << 30).unwrap();
    settings.check = caps;
    Designation::new("/no-worker".into(), settings)
}

fn state(revision: &str, uses: usize) -> Vec<u8> {
    let mut facts = Reply {
        bytes: Vec::new(),
        limit: 16 << 20,
    };
    facts.text("pkg@1").unwrap();
    facts.write(&[0]).unwrap();
    facts.text("").unwrap();
    facts.count(12).unwrap();
    facts.write(&[0; 12]).unwrap();
    facts.count(uses + 1).unwrap();
    for index in 0..=uses {
        facts.text("pkg@1/f").unwrap();
        facts.text("a").unwrap();
        facts.count(index).unwrap();
        facts.count(index + 1).unwrap();
        facts.write(&[u8::from(index == 0)]).unwrap();
    }
    facts.count(0).unwrap();
    facts.count(0).unwrap();
    let mut state = Reply {
        bytes: Vec::new(),
        limit: 16 << 20,
    };
    state.text("c").unwrap();
    state.text(revision).unwrap();
    state.write(&[0]).unwrap();
    state.text("t").unwrap();
    state.count(1).unwrap();
    state.text("p").unwrap();
    state.count(1).unwrap();
    state.text("a").unwrap();
    state.text(&"f".repeat(uses + 1)).unwrap();
    state.text("hash").unwrap();
    state.count(facts.bytes.len()).unwrap();
    state.write(&facts.bytes).unwrap();
    state.bytes
}

fn references(state: &[u8], rows: u64) -> Vec<u8> {
    let mut request = b"HIRSELWS\x02".to_vec();
    request.extend((state.len() as u64).to_le_bytes());
    request.extend(state);
    request.push(2);
    request.extend(1u64.to_le_bytes());
    request.push(b'f');
    request.extend(0u64.to_le_bytes());
    request.extend(rows.to_le_bytes());
    request
}

#[test]
fn query_requires_live_state_and_refuses_exhausted_budgets() {
    let caps = CheckLibraryCaps::REGISTRY;
    let service = grant(caps);
    let request = references(&state("a", 1), 1);
    assert_eq!(service.check(b"HIRSELWS\x03").0, 1);
    assert_eq!(service.check(&references(&[], 1)), (16, vec![]));
    assert_eq!(service.check(&references(&state("a", 1), 0)), (7, vec![]));
    assert_eq!(
        service.check_cancellable(&request, &AtomicBool::new(true)),
        (15, vec![])
    );
    for (limits, tag) in [
        (
            CheckLibraryCaps {
                memory_bytes: 1,
                ..caps
            },
            6,
        ),
        (CheckLibraryCaps { wall_ms: 0, ..caps }, 5),
        (
            CheckLibraryCaps {
                cpu_seconds: 0,
                ..caps
            },
            4,
        ),
        (
            CheckLibraryCaps {
                output_bytes: 8,
                max_raw_content_bytes: 8,
                ..caps
            },
            3,
        ),
    ] {
        assert_eq!(grant(limits).check(&request), (tag, vec![]));
    }
    let (tag, reply) = service.check(&request);
    assert_eq!(tag, 0);
    assert!(reply.starts_with(b"\x01\0\0\0c\x01\0\0\0a"));
    assert!(
        reply.ends_with(b"\x01\0\0\0\x07\0\0\0pkg@1/f\x01\0\0\0a\x01\0\0\0\x02\0\0\0\0\0\0\0\0")
    );
    assert!(service.bound.lock().unwrap().is_none());
}

#[test]
fn query_keeps_its_issued_revision_through_release_and_cancellation() {
    let service = grant(CheckLibraryCaps {
        output_bytes: 16 << 20,
        ..CheckLibraryCaps::REGISTRY
    });
    let old = Arc::new(references(&state("old", 100_000), 100_000));
    let expected = service.check(&old);
    assert_eq!(expected.0, 0);
    assert!(expected.1.starts_with(b"\x01\0\0\0c\x03\0\0\0old"));
    let changed = references(&state("new", 0), 0);
    let cancelled = AtomicBool::new(false);
    let ready = Barrier::new(2);
    let issued = old.clone();
    std::thread::scope(|scope| {
        let working = scope.spawn(|| {
            ready.wait();
            service.check_cancellable(&issued, &cancelled)
        });
        ready.wait();
        drop(old);
        let (tag, new) = service.check(&changed);
        assert_eq!(tag, 0);
        assert!(new.starts_with(b"\x01\0\0\0c\x03\0\0\0new"));
        assert!(new.ends_with(b"pkg@1/f\0\0\0\0\0\0\0\0\0"));
        cancelled.store(true, Ordering::Release);
        let result = working.join().unwrap();
        assert!(result == expected || result == (15, vec![]));
    });
}

#[test]
fn workspace_admission_bounds_frames_before_starting_a_worker() {
    let limits = CheckLibraryCaps {
        max_raw_content_bytes: 32,
        max_total_content_bytes: 64,
        output_bytes: 128,
        ..CheckLibraryCaps::REGISTRY
    };
    let service = grant(limits);
    for (op, ceiling) in [(0, 64), (1, 192), (2, 160)] {
        let mut input = b"HIRSELWS".to_vec();
        input.push(op);
        input.resize(ceiling, 0);
        assert!(service.admit(&input, None).is_ok());
        assert_eq!(
            service.check_cancellable(&input, &AtomicBool::new(true)),
            (15, vec![])
        );
        input.push(0);
        assert_eq!(service.check(&input), (3, vec![]));
    }
    assert_eq!(service.check(b"HIRSELWS\x00\x02").0, 1);
    assert!(service.bound.lock().unwrap().is_none());
}

#[test]
fn workspace_refuses_malformed_worker_status() {
    for reply in [
        vec![],
        vec![0],
        vec![7, 0],
        vec![1, 255],
        vec![11],
        vec![14],
        vec![255],
    ] {
        assert!(matches!(decode(reply), Err(Refusal::Internal(_))));
    }
    assert_eq!(decode(vec![0, 12, 34]), Ok((0, vec![12, 34])));
    assert_eq!(decode(vec![16]), Ok((16, vec![])));
}
