use super::*;

#[test]
fn take_position_wins_before_receiver_and_later_corruption() {
    use format::{Arrival, TakeBody, TakePoint};

    for (passed, body, verdict) in [
        (
            true,
            TakeBody::encode(&Arrival::Close(99)),
            Some(Mismatch::Schedule),
        ),
        (
            false,
            TakeBody::encode(&Arrival::Close(99)),
            Some(Mismatch::Take),
        ),
        (false, TakeBody::encode(&Arrival::Cancel), None),
    ] {
        let header = header(REVISION);
        let mut stream = block(&header.tape_id, 0, 0, &header.encode(REVISION).unwrap());
        let (mut payload, continuation) = Encoder::default()
            .frame(&Frame::Take {
                gap: 0,
                point: TakePoint::Operation,
                count: 0,
                body,
            })
            .unwrap();
        assert!(continuation.is_empty());
        // The checked bytes of the second frame select an undefined query.
        payload.extend([0x18, 0, 0, 0, 0xff]);
        stream.extend(block(&header.tape_id, format::END, 1, &payload));
        let mut store = Store::default();
        store.files.insert(b"t".to_vec(), stream);
        // SAFETY: the test pins the directory provider and reads an offline tape.
        let (tape, _) = unsafe {
            Tape::open(
                REVISION,
                store.dir(),
                b"t",
                Mode::Replay,
                &header,
                &expect(),
            )
        }
        .unwrap();
        let owner = Some(tape.group());
        if passed {
            hirsel_rt_kernel::recording::group::Group::reach(owner);
        }
        let take = || crate::tape::units::replay::due(owner, false, |_| None, None);
        if let Some(kind) = verdict {
            assert!(take().is_none());
            assert_eq!(
                tape.group().check(),
                Err(Fault::Diverged(Divergence { at: 1, kind }))
            );
        } else {
            assert!(matches!(
                take(),
                Some(hirsel_rt_kernel::recording::units::Due::Cancel)
            ));
            assert!(take().is_none());
            assert_eq!(tape.group().check(), Err(Fault::Corrupt));
        }
    }
}

#[test]
fn observation_coordinates_precede_its_query_object_and_arguments() {
    use format::{Deadline, Observation, Phase, TakePoint};

    let recorded = Observation::Deadline {
        op: SLEEP_UNTIL,
        clock: 2,
        at: 100,
        answer: Deadline::Passed,
    };
    let wrong = |op, clock, at| Observation::Deadline {
        op,
        clock,
        at,
        answer: Deadline::Timer,
    };
    for (phase, observed, kind) in [
        (Phase::Resume, wrong(1, 3, 99), Mismatch::Schedule),
        (
            Phase::Issue,
            Observation::Handles {
                op: 1,
                count: 3,
                reserved: false,
            },
            Mismatch::Op,
        ),
        (Phase::Issue, wrong(1, 3, 99), Mismatch::Op),
        (Phase::Issue, wrong(SLEEP_UNTIL, 3, 99), Mismatch::Object),
        (Phase::Issue, wrong(SLEEP_UNTIL, 2, 99), Mismatch::Arg),
    ] {
        let header = header(REVISION);
        let frames = [
            Frame::Observe {
                gap: 0,
                task: 0,
                point: TakePoint::Operation,
                phase: Phase::Issue,
                observation: recorded.clone(),
            },
            Frame::End {
                gap: 0,
                ending: ending(),
            },
        ];
        let mut store = Store::default();
        store.files.insert(b"t".to_vec(), encode(&header, &frames));
        // SAFETY: the directory and its bytes stay pinned through the replay.
        let (tape, _) = unsafe {
            Tape::open(
                REVISION,
                store.dir(),
                b"t",
                Mode::Replay,
                &header,
                &expect(),
            )
        }
        .unwrap();
        let owner = tape.group();
        assert!(
            owner
                .with(|live| live.observe(0, phase, observed))
                .unwrap()
                .is_none()
        );
        assert_eq!(
            owner.check(),
            Err(Fault::Diverged(Divergence { at: 1, kind }))
        );
    }
}

#[test]
fn spawn_checks_the_supplied_tasks_grant_before_admission() {
    unsafe extern "C" fn child(_: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: the parent lends its counter exclusively until join.
        unsafe { **input.cast::<*mut usize>() += 1 };
        0
    }

    let refused: u8 = include_str!("../../../include/hirsel_core_rt_tasks.h")
        .lines()
        .find_map(|line| line.strip_prefix("#define HIRSEL_CORE_SPAWN_TAPE_REFUSED "))
        .unwrap()
        .parse()
        .unwrap();
    let mut store = Store::default();
    let source = Counted::new(None);
    let mut failures = Vec::new();
    tests::in_task(false, &mut |context| {
        // SAFETY: the root pins both providers and joins every admitted child.
        unsafe {
            let grant = |tape: &Tape| {
                tape.on_tape(BareGrant::Tasks, (source.provider(), 0))
                    .unwrap()
            };
            let spawn = move |word, bytes| {
                let mut runs = 0usize;
                let mut input = &raw mut runs;
                let before = (*context).available();
                let result = hirsel_core_spawn(
                    context,
                    word,
                    bytes,
                    (&raw mut input).cast(),
                    child,
                    layout::<*mut usize>(),
                    7,
                );
                if result.task.is_null() {
                    assert_eq!((result.available, (*context).available()), (before, before));
                    assert_eq!(input, &raw mut runs);
                } else {
                    let joined = hirsel_core_join(context, result.task, ptr::null_mut(), 8);
                    assert_eq!((joined.status, joined.kind), (0, 0));
                }
                (result.status, result.task.is_null(), runs)
            };
            let header = header(REVISION);
            let (record, _) = Tape::open(
                REVISION,
                store.dir(),
                b"t",
                Mode::Record,
                &header,
                &expect(),
            )
            .unwrap();
            let (provider, handle) = grant(&record);
            let old = (*host_file::files(context))
                .registry
                .grant(provider, handle);
            let marker = hirsel_rt_kernel::entry::Grant {
                kind: hirsel_core_ids::launch::GrantKind::Tasks as u8,
                provider: ptr::null(),
                handle: 0,
                terminal: false,
            };
            let grants = [
                hirsel_rt_kernel::entry::Grant {
                    provider: &provider,
                    handle,
                    ..marker
                },
                marker,
            ];
            let mut stderr = Vec::new();
            let mut config = crate::provider_tests::config(ptr::null(), 0, &mut stderr);
            config.capabilities = grants.as_ptr();
            config.capabilities_len = grants.len();
            let previous = (*context).run;
            (*context).run = &config;
            assert_eq!(spawn(old, 4096), (0, false, 1));
            record.end(&ending()).unwrap();
            failures.push(spawn(old, 4096));
            failures.push(spawn(1, 4096));
            assert_eq!(spawn(2, 4096), (0, false, 1));
            (*context).run = previous;

            let (replay, _) = Tape::open(
                REVISION,
                store.dir(),
                b"t",
                Mode::Replay,
                &header,
                &expect(),
            )
            .unwrap();
            let (provider, handle) = grant(&replay);
            let current = (*host_file::files(context))
                .registry
                .grant(provider, handle);
            failures.push(spawn(old, 4096));
            assert_eq!(spawn(current, 4096), (0, false, 1));
            let fault = replay.on_tape_args(&[]).unwrap_err();
            assert!(matches!(fault, Fault::Diverged(_)));
            failures.push(spawn(current, 4096));
            failures.push(spawn(current, u64::MAX));
            assert_eq!(replay.end(&ending()), Err(fault));

            let plain = (*host_file::files(context))
                .registry
                .grant(source.provider(), 0);
            assert_eq!(spawn(plain, 4096), (0, false, 1));
            assert_eq!(spawn(plain, u64::MAX), (0, true, 0));
        }
    });
    assert_eq!(failures, [(refused, true, 0); 5]);
}
