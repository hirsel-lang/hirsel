use super::*;
use crate::operator::{ClassCeiling, Code, Disposal};

pub(in crate::launcher) fn line(param: &str, children: u64, memory: Option<u64>) -> ClassLine {
    ClassLine {
        delegation: None,
        param: param.into(),
        code: Code::Published(Vec::new(), 2),
        ceiling: ClassCeiling {
            front: None,
            other: Vec::new(),
            cores: None,
        },
        children,
        memory,
        retire: Disposal::Keep,
        room: None,
        fork: None,
        origin: None,
        asset_bytes: 0,
        net_allowances: None,
    }
}

fn state() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn approved(event: Event) -> Vec<ClassLine> {
    let Event::DevClasses(_, _, _, _, approved) = event else {
        panic!("not a class request: {event:?}");
    };
    approved
}

/// The lines a checked plan asks for never reach the Catalog as approval: only the
/// developer's recorded approval for that member does.
#[test]
fn a_checked_plan_carries_no_approval() {
    let dir = state();
    let checked = [(2, line("sites", 8, None))];
    let mut approval = ClassApproval::load(dir.path()).unwrap();
    assert!(approved(approval.request(1, "hub", &[0; 32], &checked)).is_empty());
    approval
        .approve(
            dir.path(),
            "hub",
            vec![line("sites", 2, None)],
            (1, u64::MAX),
        )
        .unwrap();
    assert_eq!(
        approved(approval.request(2, "hub", &[0; 32], &checked)),
        [line("sites", 2, None)]
    );
    assert!(approved(approval.request(3, "web", &[0; 32], &checked)).is_empty());
}

/// One approval serves every later session; a re-approval replaces only its member's lines.
#[test]
fn an_approval_outlives_the_session_that_recorded_it() {
    let dir = state();
    let mut approval = ClassApproval::load(dir.path()).unwrap();
    approval
        .approve(
            dir.path(),
            "hub",
            vec![line("sites", 2, None)],
            (2, u64::MAX),
        )
        .unwrap();
    approval
        .approve(
            dir.path(),
            "admin",
            vec![line("tenants", 1, None)],
            (2, u64::MAX),
        )
        .unwrap();
    approval
        .approve(
            dir.path(),
            "hub",
            vec![line("sites", 5, None)],
            (2, u64::MAX),
        )
        .unwrap();
    let reloaded = ClassApproval::load(dir.path()).unwrap();
    assert_eq!(reloaded, approval);
    assert_eq!(reloaded.lines("hub"), [line("sites", 5, None)]);
    assert_eq!(reloaded.lines("admin"), [line("tenants", 1, None)]);
}

/// Every approved child may be live beside every member, each with a replacement journal
/// slot; a sum that overflows is refused rather than wrapped.
#[test]
fn headroom_admits_every_approved_child() {
    let dir = state();
    let mut approval = ClassApproval::load(dir.path()).unwrap();
    assert_eq!(
        approval.headroom(2).unwrap(),
        Headroom {
            max_places: 2,
            journal_slots: 4
        }
    );
    let lines = vec![line("sites", 3, None), line("jobs", 4, None)];
    let grown = approval
        .approve(dir.path(), "hub", lines, (2, u64::MAX))
        .unwrap();
    assert_eq!(
        grown,
        Headroom {
            max_places: 9,
            journal_slots: 18
        }
    );
    assert_eq!(approval.headroom(2).unwrap(), grown);
    assert!(
        approval
            .approve(
                dir.path(),
                "web",
                vec![line("many", u64::MAX, None)],
                (2, u64::MAX)
            )
            .is_err()
    );
    assert!(approval.headroom(u64::MAX / 2).is_err());
    assert_eq!(ClassApproval::load(dir.path()).unwrap(), approval);
}

/// An approval whose children cannot fit the host's memory is refused before it is
/// recorded, so the last approval stays in force.
#[test]
fn an_approval_past_the_host_memory_is_not_recorded() {
    let dir = state();
    let mut approval = ClassApproval::load(dir.path()).unwrap();
    let fits = vec![line("sites", 4, Some(1 << 20))];
    approval
        .approve(dir.path(), "hub", fits.clone(), (1, 4 << 20))
        .unwrap();
    let one_byte_short = (1, (5 << 20) - 1);
    let wider = vec![line("sites", 5, Some(1 << 20))];
    assert!(
        approval
            .approve(dir.path(), "hub", wider.clone(), one_byte_short)
            .is_err()
    );
    let overflow = vec![line("sites", 2, Some(u64::MAX))];
    assert!(
        approval
            .approve(dir.path(), "hub", overflow, (1, u64::MAX))
            .is_err()
    );
    assert_eq!(approval.lines("hub"), fits);
    assert_eq!(ClassApproval::load(dir.path()).unwrap().lines("hub"), fits);
    approval
        .approve(dir.path(), "hub", wider.clone(), (1, 5 << 20))
        .unwrap();
    assert_eq!(ClassApproval::load(dir.path()).unwrap().lines("hub"), wider);
}

/// A damaged approval file is refused, never read as no approval or as a shorter one.
#[test]
fn a_damaged_approval_is_refused() {
    let dir = state();
    let mut approval = ClassApproval::load(dir.path()).unwrap();
    approval
        .approve(
            dir.path(),
            "hub",
            vec![line("sites", 2, None)],
            (1, u64::MAX),
        )
        .unwrap();
    let path = dir.path().join(APPROVAL_FILE);
    let bytes = std::fs::read(&path).unwrap();
    for damaged in [
        &bytes[..bytes.len() - 1],
        &[bytes.as_slice(), &[0]].concat(),
    ] {
        std::fs::write(&path, damaged).unwrap();
        assert!(ClassApproval::load(dir.path()).is_err());
    }
}
