use super::*;
use crate::launcher::{
    Admission, admit,
    admitting::Admissions,
    objects::Records,
    ready::{Readiness, ReadyEvent},
    supervision::GroupAdmitState,
};
use hirsel_code_admission::ObjectKind;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_core_driver::test_fixtures::admission::{Fixture, limits};
use std::sync::Arc;

fn await_events(
    admissions: &mut Admissions,
    poll: &Readiness,
    done: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut events = Vec::new();
    while !done(&events) {
        assert!(Instant::now() < deadline, "timed out with {events:?}");
        events.extend(admissions.pump());
        events.extend(admissions.notes().events);
        poll.wait(Some(Duration::from_millis(20)), &mut [ReadyEvent::EMPTY; 8])
            .unwrap();
    }
    events
}

#[test]
fn approved_publication_uses_the_held_closure() {
    let dir = tempfile::tempdir().unwrap();
    let objects = dir.path().join("records");
    fs::create_dir(&objects).unwrap();
    let records = Arc::new(Records::open(&objects).unwrap());
    let poll = Readiness::new().unwrap();
    let ad = Admission::open(
        hirsel_compiler_id::IDENTITY,
        dir.path(),
        records,
        limits(),
        1 << 20,
        Default::default(),
    )
    .unwrap();
    let mut admissions = Admissions::new(&poll, ad).unwrap();
    let fixture = Fixture::leaf();
    let (root, _) = fixture.request();
    let deadline = admit::fixture_deadline_ms();
    let first = attempt(1);
    let approved = attempt(2);
    let admit = |admissions: &mut Admissions, group: Group, owner, input, approvals| {
        let at = dir.path().join(&group.name);
        admissions.admit(
            &poll,
            GroupAdmitState::Active,
            group,
            owner,
            input,
            approvals,
            (None, at),
            deadline,
        )
    };
    assert!(
        admit(
            &mut admissions,
            group(),
            first,
            Input::Attested(root.0.to_vec(), fixture.recipe.encode()),
            Approvals::default()
        )
        .is_none()
    );
    let need = await_events(&mut admissions, &poll, |events| {
        events.iter().any(|e| matches!(e, Event::Need(_, _, true)))
    });
    let keys: Vec<_> = need
        .into_iter()
        .flat_map(|event| match event {
            Event::Need(owner, keys, _) if owner == first => keys,
            other => panic!("unexpected admission event: {other:?}"),
        })
        .collect();
    assert!(admissions.data(first, &fixture.objects(&keys)).is_none());
    assert!(admissions.end(first).is_none());
    let shown = await_events(&mut admissions, &poll, |seen| !seen.is_empty());
    let [Event::Admitted(owner, shown_root, summary, display)] = shown.as_slice() else {
        panic!("expected a verified offer, got {shown:?}");
    };
    assert_eq!((*owner, shown_root.as_slice()), (first, root.0.as_slice()));
    let recipe = CodeStore::new(dir.path().join("code")).path(ObjectKind::Recipe, root);
    assert!(
        !recipe.exists(),
        "verification is still private at approval"
    );

    admissions.hold(first);
    let other_group = Group {
        name: "other".into(),
        incarnation: group().incarnation,
    };
    let mut other = Fixture::leaf();
    other.recipe.launch.root_limit += 1;
    let (other_root, _) = other.request();
    for (n, group, offered, policy) in [
        (3, group(), other_root, Approvals::default()),
        (4, other_group, root, Approvals::default()),
        (
            5,
            group(),
            root,
            Approvals {
                recording: true,
                ..Approvals::default()
            },
        ),
    ] {
        assert_eq!(
            admit(
                &mut admissions,
                group,
                attempt(n),
                Input::ApprovedPublication(offered.0.to_vec(), first),
                policy
            ),
            Some(Event::AdmissionFailed(
                attempt(n),
                Failure::Denied("the held admission has a different recipe or authority".into(),)
            ))
        );
        assert!(!recipe.exists());
        assert!(
            fs::read_dir(objects.join("assemblies"))
                .unwrap()
                .next()
                .is_none()
        );
    }
    assert!(
        admit(
            &mut admissions,
            group(),
            approved,
            Input::ApprovedPublication(root.0.to_vec(), first),
            Approvals::default()
        )
        .is_none()
    );
    assert_eq!(
        await_events(&mut admissions, &poll, |seen| !seen.is_empty()),
        [Event::Admitted(
            approved,
            root.0.to_vec(),
            summary.clone(),
            display.clone()
        )],
        "approval must use the held proof without fetching even the recipe"
    );
    assert!(
        !recipe.exists(),
        "approval alone must not publish the recipe"
    );
    assert_eq!(
        admit(
            &mut admissions,
            group(),
            approved,
            Input::ApprovedPublication(root.0.to_vec(), first),
            Approvals::default()
        ),
        Some(Event::AdmissionFailed(
            approved,
            Failure::Invalid("the attempt is admitting".into())
        ))
    );
    assert!(!recipe.exists());
    assert!(
        fs::read_dir(objects.join("assemblies"))
            .unwrap()
            .next()
            .is_none()
    );
    admissions.cancel(approved);
    let staging = dir.path().join("code/staging");
    assert!(
        await_events(&mut admissions, &poll, |_| fs::read_dir(&staging)
            .unwrap()
            .next()
            .is_none())
        .is_empty()
    );
    assert!(
        !recipe.exists(),
        "cancellation must discard the staged closure"
    );
}
