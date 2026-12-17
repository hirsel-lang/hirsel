use super::{Attempt, ImageRef, InitialRequest, activated, plan_request};

const OLD: [u8; 32] = [0x0a; 32];
const NEW: [u8; 32] = [0x0b; 32];

fn serving(number: u64, identity: [u8; 32]) -> Option<ImageRef> {
    Some(ImageRef {
        root_limit: 0,
        number,
        identity,
        build: None,
    })
}

fn attempt(generation: u64, release: Option<[u8; 32]>) -> Option<Attempt> {
    Some(Attempt {
        generation,
        release,
    })
}

/// Bug law: an edit is Activated exactly when the serving image is the
/// attempted generation with the attempted release. The previous rule counted
/// any change of the serving generation number, so a first cycle (no
/// predecessor) whose generation 5 install failed and whose generation 4
/// reopened reported generation 4 as Activated.
#[test]
fn edit_activates_only_on_the_exact_attempted_generation_and_release() {
    let cases = [
        (
            "exact attempt serves",
            attempt(5, Some(NEW)),
            serving(5, NEW),
            true,
        ),
        (
            "failed install reopened the previous generation",
            attempt(5, Some(NEW)),
            serving(4, OLD),
            false,
        ),
        (
            "attempted generation serves another release",
            attempt(5, Some(NEW)),
            serving(5, OLD),
            false,
        ),
        (
            "attempted release serves under another generation",
            attempt(5, Some(NEW)),
            serving(4, NEW),
            false,
        ),
        (
            "uncertain install: release never reported, previous generation serves",
            attempt(5, None),
            serving(4, OLD),
            false,
        ),
        (
            "uncertain install: release never reported, attempted generation number serves",
            attempt(5, None),
            serving(5, NEW),
            false,
        ),
        (
            "nothing reopened after a failed install",
            attempt(5, Some(NEW)),
            None,
            false,
        ),
        (
            "cycle failed before allocating a generation",
            None,
            serving(4, OLD),
            false,
        ),
        (
            "a newer generation superseded the awaited one",
            attempt(5, Some(NEW)),
            serving(6, [0x0c; 32]),
            false,
        ),
    ];
    for (case, attempt, serving, expected) in cases {
        assert_eq!(activated(attempt, serving), expected, "{case}");
    }
}

#[test]
fn plan_request_routes_dedicated_packed_and_grant_transitions() {
    let key = hirsel_core_ids::ContentHash([0x11; 32]);
    let why = "the release serves in a dedicated process";

    assert_eq!(
        plan_request(None, None, None),
        (InitialRequest::Module, None)
    );
    assert_eq!(
        plan_request(None, None, Some(why)),
        (InitialRequest::Program, Some(why))
    );
    assert_eq!(
        plan_request(Some(key), Some(false), Some(why)),
        (InitialRequest::Program, None)
    );
    assert_eq!(
        plan_request(Some(key), Some(true), Some(why)),
        (InitialRequest::Program, Some(why))
    );
    assert_eq!(
        plan_request(Some(key), Some(false), None),
        (InitialRequest::Probe(key), None)
    );
    assert_eq!(
        plan_request(Some(key), Some(true), None),
        (InitialRequest::Module, None)
    );
}
