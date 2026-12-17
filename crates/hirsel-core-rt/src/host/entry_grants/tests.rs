use super::*;
use hirsel_core_ids::launch::GrantKind;
use hirsel_core_ids::launch::Metadata;
use hirsel_core_ids::launch::READ_ONLY_DIR_PREFIX;
use hirsel_core_net::{LaunchBinding, LaunchParameter, LaunchPlan, MaskedGrant};
use std::io;
use std::os::unix::net::UnixStream;

fn open(workdir: &std::path::Path, plan: &LaunchPlan) -> Result<(), io::ErrorKind> {
    let scope = ExecutionScope {
        workdir: std::fs::File::open(workdir).unwrap().into(),
        assets: None,
        args: Vec::new(),
        launch: Metadata::source("test", 1, false),
        stdout: None,
        stderr: None,
        serving: None,
    };
    match ExecutionGrants::open(plan, scope) {
        Ok(_) => Ok(()),
        Err(ExecutionRefusal::Startup(error)) => Err(error.kind()),
        Err(other) => panic!("{other:?}"),
    }
}

/// A relative designation resolves in the Execution's workdir, never in
/// the process's working directory.
#[test]
fn relative_directories_resolve_in_each_workdir() {
    let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::create_dir(first.path().join("seen")).unwrap();
    let slots = [format!("{READ_ONLY_DIR_PREFIX}seen"), "made".into()];
    let plan = LaunchPlan {
        parameters: slots
            .into_iter()
            .enumerate()
            .map(|(index, slot)| LaunchParameter {
                index: index as u64,
                name: format!("dir{index}"),
                binding: LaunchBinding::Dir(Some(slot)),
            })
            .collect(),
        net_rules: Vec::new(),
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    assert_eq!(open(first.path(), &plan), Ok(()));
    assert!(first.path().join("made").is_dir());
    // The read-only directory exists only in the first workdir.
    assert_eq!(open(second.path(), &plan), Err(io::ErrorKind::NotFound));
    assert!(!second.path().join("made").exists());
    std::fs::create_dir(second.path().join("seen")).unwrap();
    assert_eq!(open(second.path(), &plan), Ok(()));
    assert!(second.path().join("made").is_dir());
}

#[test]
fn packed_directory_store_keeps_xdg_grants_in_scratch() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    let scratch = dir.path().join("scratch");
    let outside = dir.path().join("outside");
    for path in [&store, &scratch, &outside] {
        std::fs::create_dir(path).unwrap();
    }
    let plan = LaunchPlan {
        parameters: ["live", "\0xdg-state:app"]
            .into_iter()
            .enumerate()
            .map(|(index, slot)| LaunchParameter {
                index: index as u64,
                name: format!("dir{index}"),
                binding: LaunchBinding::Dir(Some(slot.into())),
            })
            .collect(),
        net_rules: Vec::new(),
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    let start = || {
        let ((front, _f), (control, _c)) =
            (UnixStream::pair().unwrap(), UnixStream::pair().unwrap());
        let store = std::fs::File::open(&store).unwrap();
        ExecutionGrants::open_serving(
            &plan,
            ExecutionScope {
                workdir: store.try_clone().unwrap().into(),
                assets: None,
                args: Vec::new(),
                launch: Metadata::source("test", 1, false),
                stdout: None,
                stderr: None,
                serving: Some(ServingScope {
                    front,
                    control,
                    places: None,
                    scratch: scratch.clone(),
                }),
            },
            None,
            Default::default(),
            Some(store.into()),
            Default::default(),
        )
    };

    start().unwrap();
    let granted = scratch.join(".xdg/state/app");
    assert!(granted.is_dir());
    assert!(!store.join(".xdg").exists());
    std::fs::remove_dir(&granted).unwrap();
    std::os::unix::fs::symlink(&outside, &granted).unwrap();
    assert!(matches!(start(), Err(ExecutionRefusal::Startup(_))));
    assert!(std::fs::read_dir(outside).unwrap().next().is_none());
}

fn serve(plan: &LaunchPlan, places: bool) -> Result<(), ExecutionRefusal> {
    let dir = tempfile::tempdir().unwrap();
    let ((front, _f), (control, _c)) = (UnixStream::pair().unwrap(), UnixStream::pair().unwrap());
    let (stream, _p) = UnixStream::pair().unwrap();
    let scope = ExecutionScope {
        workdir: std::fs::File::open(dir.path()).unwrap().into(),
        assets: None,
        args: Vec::new(),
        launch: Metadata::source("test", 1, false),
        stdout: None,
        stderr: None,
        serving: Some(ServingScope {
            front,
            control,
            places: places.then_some(stream),
            scratch: dir.path().into(),
        }),
    };
    ExecutionGrants::open(plan, scope).map(drop)
}

#[test]
fn serving_grants_refuse_process_only_parameters_and_sockets() {
    let mut plan = LaunchPlan {
        parameters: vec![LaunchParameter {
            index: 0,
            name: "grant".into(),
            binding: LaunchBinding::Masked {
                kind: MaskedGrant::Handover,
                granted: false,
            },
        }],
        net_rules: vec![],
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    let refused = |plan: &LaunchPlan, kind: GrantKind| {
        assert!(matches!(serve(plan, false), Err(ExecutionRefusal::Kind(k)) if k == kind as u8));
    };
    refused(&plan, GrantKind::Handover);
    plan.parameters[0].binding = LaunchBinding::Cores(Some(1));
    refused(&plan, GrantKind::Cores);
    plan.parameters[0].binding = LaunchBinding::Masked {
        kind: MaskedGrant::Net,
        granted: true,
    };
    for rule in [
        "UdpBind 127.0.0.0/8 0-65535",
        "UnixConnect peer service.sock",
    ] {
        plan.net_rules = vec![hirsel_core_net::GrantRule::parse(rule).unwrap()];
        refused(&plan, GrantKind::Net);
    }
    plan.net_rules =
        vec![hirsel_core_net::GrantRule::parse("Connect 127.0.0.0/8 443-443").unwrap()];
    serve(&plan, false).unwrap();
}

/// A packed Hub's `Places` grant is served from the `places` stream its start
/// carries, as a dedicated child's is from `HIRSEL_PLACES`: without the stream the
/// grant has no service, and a stream the plan does not take is refused.
#[test]
fn a_packed_places_grant_takes_the_stream_of_its_start() {
    let plan = |binding| LaunchPlan {
        parameters: vec![LaunchParameter {
            index: 0,
            name: "rooms".into(),
            binding,
        }],
        net_rules: Vec::new(),
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    assert!(serve(&plan(LaunchBinding::Places), true).is_ok());
    assert!(serve(&plan(LaunchBinding::Places), false).is_err());
    let bare = LaunchPlan {
        parameters: Vec::new(),
        ..plan(LaunchBinding::Places)
    };
    assert!(serve(&bare, true).is_err());
    // HC-6: a closure that accepts same-host links takes the stream without a grant.
    let accepting = LaunchPlan {
        accepts_place_links: true,
        ..bare
    };
    assert!(serve(&accepting, true).is_ok());
}

#[test]
fn application_grants_cannot_cover_the_launcher_or_operator() {
    use hirsel_test_platform::process;
    use std::os::unix::{fs::symlink, net::UnixListener};
    use std::path::Path;
    const CHILD: &str = "HIRSEL_PRIVATE_GRANTS_LAW";
    let Some(root) = std::env::var_os(CHILD) else {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let work = state.join("groups/app");
        std::fs::create_dir_all(&work).unwrap();
        let op = root.path().join("control/socket");
        std::fs::create_dir(op.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&op).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "the test gives a temporary socket a second name without publishing durable state"
        )]
        std::fs::hard_link(&op, work.join("alias.sock")).unwrap();
        symlink(&state, work.join("state-alias")).unwrap();
        symlink(op.parent().unwrap(), work.join("control-alias")).unwrap();
        let mut child = process::command();
        child
            .env(CHILD, root.path())
            .env("HIRSEL_LAUNCHER_PRIVATE_STATE", &state)
            .env("HIRSEL_LAUNCHER_OPERATOR_SOCKET", &op);
        process::run_exactly(
            child,
            "host::entry_grants::tests::application_grants_cannot_cover_the_launcher_or_operator",
        );
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        return;
    };
    let root = Path::new(&root);
    let work = root.join("state/groups/app");
    let private = hirsel_rt_host::os::launcher_paths::LauncherPaths {
        state: root.join("state"),
        operator: root.join("control/socket"),
    };
    let check = |plan: &LaunchPlan| {
        let admitted = private.check_plan(plan, &work).map_err(|why| why.kind());
        let installed = open(&work, plan);
        assert_eq!(
            admitted, installed,
            "admission and grant installation disagree"
        );
        installed
    };
    let mut plan = LaunchPlan {
        parameters: Vec::new(),
        net_rules: Vec::new(),
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    let dir = |path: &str| LaunchParameter {
        index: 0,
        name: "dir".into(),
        binding: LaunchBinding::Dir(Some(path.into())),
    };
    plan.parameters = vec![dir(".")];
    assert_eq!(check(&plan), Ok(()));
    for path in [
        root.to_str().unwrap(),
        "state-alias",
        "control-alias",
        root.join("state/new").to_str().unwrap(),
    ] {
        plan.parameters = vec![dir(path)];
        assert_eq!(check(&plan), Err(io::ErrorKind::PermissionDenied), "{path}");
    }
    assert!(!root.join("state/new").exists());
    plan.parameters = vec![LaunchParameter {
        index: 0,
        name: "net".into(),
        binding: LaunchBinding::Masked {
            kind: MaskedGrant::Net,
            granted: true,
        },
    }];
    let mut grant = |base: &Path, path: &str| {
        let grants = hirsel_core_net::NetGrant::parse([
            format!("UnixRoot control {}", base.display()),
            format!("UnixConnect control {path}"),
        ])
        .unwrap();
        plan.net_rules = grants.rules;
        plan.unix_roots = grants.roots;
        check(&plan)
    };
    assert_eq!(grant(Path::new("."), "peer.sock"), Ok(()));
    assert_eq!(
        grant(Path::new("."), "alias.sock"),
        Err(io::ErrorKind::PermissionDenied)
    );
    assert_eq!(
        grant(&work.join("control-alias"), "socket"),
        Err(io::ErrorKind::PermissionDenied)
    );
    assert_eq!(
        grant(&work.join("state-alias"), "operator.sock"),
        Err(io::ErrorKind::PermissionDenied)
    );
}

#[test]
fn management_replies_keep_their_shapes() -> std::io::Result<()> {
    hirsel_rt_host::places::check_management_reply_shapes()
}

#[test]
#[cfg(feature = "record")]
fn cut_surfaces_refuse_under_recording_before_send() -> std::io::Result<()> {
    hirsel_rt_host::places::check_cut_recording_refusal(crate::tape::test_taped_provider())
}

#[test]
fn numbered_places_answers_route_by_id_within_the_window() -> std::io::Result<()> {
    hirsel_rt_host::places::check_numbered_exchanges()
}

#[test]
fn cancelled_management_withdraws_unsent_and_drains_in_flight() -> std::io::Result<()> {
    hirsel_rt_host::places::check_cancelled_management_withdraws_unsent_and_drains_in_flight()
}

#[test]
fn link_answers_and_offers_carry_their_carriers() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_carriers()
}

#[test]
fn dropped_tier0_offer_answers_gone_immediately() -> std::io::Result<()> {
    if hirsel_test_platform::process::run_isolated(
        "host::entry_grants::tests::dropped_tier0_offer_answers_gone_immediately",
    ) {
        return Ok(());
    }
    hirsel_rt_kernel::units::HostPool::scope(1, 64 << 20, |_| {
        hirsel_rt_host::places::check_dropped_tier0_offer_answers_gone()
    })
    .map_err(std::io::Error::other)?
}

#[test]
fn link_ops_225_to_228_translate_frame_gate_and_sequence_ordinals() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_ops_225_to_228()
}

#[test]
fn split_hub_tier1_carriers_cross_the_relay_and_unclaimed_ones_close() -> std::io::Result<()> {
    hirsel_rt_host::places::check_split_hub_tier1_relay()
}

#[test]
fn link_send_parks_wakes_rejects_second_and_cancels_cleanly() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_send_parking_and_cancel()
}

#[test]
#[cfg(feature = "record")]
fn link_ops_225_to_228_refuse_under_recording_before_side_effect() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_ops_recording_refusal(crate::tape::test_taped_provider())
}

#[test]
fn link_close_both_signals_gone_and_frees_slot() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_close_both()
}

#[test]
fn link_close_split_half_preserves_other_direction_and_frees_on_second_half() -> std::io::Result<()>
{
    hirsel_rt_host::places::check_link_close_split_half()
}

#[test]
fn link_close_is_idempotent_on_closed_and_unknown_ordinals() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_close_idempotent_and_unknown()
}

#[test]
#[cfg(feature = "record")]
fn link_close_is_noop_under_recording() -> std::io::Result<()> {
    hirsel_rt_host::places::check_link_close_recording_noop(crate::tape::test_taped_provider())
}

#[test]
fn tier0_link_ordinary_memory_accounting_law() -> std::io::Result<()> {
    hirsel_rt_host::places::check_tier0_ordinary_memory_accounting()
}

#[test]
fn tier0_link_payer_release_on_refusal_and_cancel_law() -> std::io::Result<()> {
    hirsel_rt_host::places::check_tier0_payer_release_on_refusal_and_cancel()
}

#[test]
fn tier0_link_bidirectional_close_progress_and_teardown_law() -> std::io::Result<()> {
    hirsel_rt_host::places::check_tier0_bidirectional_close_progress_and_teardown()
}

#[test]
fn accept_only_run_accepts_inbound_links_and_non_accepting_refuses() -> std::io::Result<()> {
    use hirsel_core_ids::launch::exchange::{Carrier, Exchange, LinkKind, LinkSource, Message};
    use hirsel_rt_host::places::{
        hirsel_core_place_hosted, hirsel_core_place_link_accept, hirsel_core_place_link_send,
    };
    const HOSTED_ASK: &[u8] = &[21, 3, 0, 0, 0, 0, 0, 0, 0, b'a', b's', b'k'];
    use hirsel_rt_kernel::{
        Context,
        process::{Config, MainResult, View},
        provider::{Buffer, IoError},
        run_stop::{Execution, run_contained_worker},
    };
    use std::io::Write;
    use std::num::NonZeroU64;

    let open_serving_plan = |accepts_place_links: bool, places: Option<UnixStream>| {
        let dir = tempfile::tempdir().unwrap();
        let ((front, _f), (control, _c)) =
            (UnixStream::pair().unwrap(), UnixStream::pair().unwrap());
        let plan = LaunchPlan {
            parameters: Vec::new(),
            net_rules: Vec::new(),
            unix_roots: Default::default(),
            env_patterns: None,
            root_limit: 1 << 20,
            place_allowance: None,
            accepts_place_links,
            target: "test".into(),
        };
        let scope = ExecutionScope {
            workdir: std::fs::File::open(dir.path()).unwrap().into(),
            assets: None,
            args: Vec::new(),
            launch: Metadata::source("test", 1, false).with_serving_generation(1),
            stdout: None,
            stderr: None,
            serving: Some(ServingScope {
                front,
                control,
                places,
                scratch: dir.path().into(),
            }),
        };
        (dir, ExecutionGrants::open(&plan, scope))
    };

    // 1. Accept-only run (`accepts_place_links: true`, no Places/Hub/ChildCall grant)
    //    succeeds on op 228, can send on the accepted ordinal via op 226, refuses under
    //    a foreign operand without consuming the offer,
    //    and observes Gone (3) once the peer closes.
    let (stream, mut peer) = UnixStream::pair()?;
    let (_dir_ok, grants_ok) = open_serving_plan(true, Some(stream));
    let grants_ok = grants_ok.expect("accept-only run admits places stream");
    let config_ok = grants_ok.config();

    let offer = Exchange {
        id: NonZeroU64::new(1).unwrap(),
        message: Message::Offer {
            kind: LinkKind::Wire,
            carrier: Carrier::Tier0(*b"accept-only-tok!"),
            registration: 77,
            source: LinkSource::Host,
        },
    }
    .encode()
    .unwrap();
    peer.write_all(&offer)?;
    let hosted_peer = std::thread::spawn(move || -> std::io::Result<()> {
        use std::io::Read;
        for answer in [&[2][..], &[0, b'o', b'k'][..]] {
            let mut size = [0; 8];
            peer.read_exact(&mut size)?;
            let mut frame = vec![0; u64::from_le_bytes(size) as usize];
            peer.read_exact(&mut frame)?;
            assert_eq!(frame, HOSTED_ASK);
            peer.write_all(&(answer.len() as u64).to_le_bytes())?;
            peer.write_all(answer)?;
        }
        Ok(())
    });

    unsafe extern "C" fn accept_only_entry(
        context: *mut Context,
        config: *const Config,
        _result: *mut MainResult,
    ) -> u8 {
        let mut out = Buffer {
            data: std::ptr::null_mut(),
            len: 0,
            capacity: 0,
        };
        let entry =
            unsafe { hirsel_rt_host::runner_bindings::hirsel_core_serving_entry(context, 4) };
        assert_ne!(entry, 0);
        // A missing operand, the actual Args grant, and a dynamic grant all
        // refuse without charging room or consuming the queued offer.
        let config = unsafe { &*config };
        let args = (0..config.capabilities_len)
            .find(|&at| unsafe { (*config.capabilities.add(at)).is(GrantKind::Args) })
            .unwrap() as u64
            + 1;
        let before = unsafe { (*context).available() };
        for foreign in [0, args, hirsel_rt_host::host_file::DYNAMIC_GRANT | 1] {
            let denied = unsafe {
                hirsel_core_place_link_accept(context, foreign, 1 << 16, &raw mut out, 0)
            };
            assert_eq!(
                (denied.status, denied.error, denied.value),
                (0, IoError::OK, 4)
            );
            assert_eq!(out.len, 0);
            assert_eq!(unsafe { (*context).available() }, before);
        }

        // Live accept takes the queued offer -> ordinal 1, Wire, registration 77, Source::Host.
        let acc =
            unsafe { hirsel_core_place_link_accept(context, entry, 1 << 16, &raw mut out, 0) };
        assert_eq!((acc.status, acc.error, acc.value), (0, IoError::OK, 0));
        let bytes = unsafe { std::slice::from_raw_parts(out.data, out.len) };
        assert_eq!(bytes.len(), 8 + 1 + 8 + 1);
        let ordinal = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        assert_eq!(ordinal, 1);
        assert_eq!(bytes[8], LinkKind::Wire as u8);
        assert_eq!(u64::from_le_bytes(bytes[9..17].try_into().unwrap()), 77);
        assert_eq!(bytes[17], 2); // Source::Host

        // Op 226 resolves the accepted ordinal through the same accept-only attachment.
        let payload = b"hello";
        let frame = View {
            data: payload.as_ptr(),
            len: payload.len(),
        };
        let sent = unsafe { hirsel_core_place_link_send(context, ordinal, &raw const frame, 0) };
        assert_eq!((sent.status, sent.error, sent.value), (0, IoError::OK, 0));

        // Only this run's entry sends, and only the exact hosted frame; the peer fails
        // the run on any other frame it receives.
        let hosted = |operand: u64, ask: &[u8]| {
            let ask = View {
                data: ask.as_ptr(),
                len: ask.len(),
            };
            let mut reply = Buffer {
                data: std::ptr::null_mut(),
                len: 0,
                capacity: 0,
            };
            let outcome = unsafe {
                hirsel_core_place_hosted(context, operand, &raw const ask, &raw mut reply, 0)
            };
            assert_eq!((outcome.status, outcome.error), (0, IoError::OK));
            let payload = if reply.len == 0 {
                Vec::new()
            } else {
                unsafe { std::slice::from_raw_parts(reply.data, reply.len) }.to_vec()
            };
            (outcome.value, payload)
        };
        let mut tailed = HOSTED_ASK.to_vec();
        tailed.push(0);
        let mut other = HOSTED_ASK.to_vec();
        other[0] = 22;
        assert_eq!(hosted(args, HOSTED_ASK), (4, Vec::new()));
        assert_eq!(hosted(entry, &tailed), (4, Vec::new()));
        assert_eq!(hosted(entry, &other), (4, Vec::new()));
        assert_eq!(hosted(entry, &HOSTED_ASK[..11]), (4, Vec::new()));
        assert_eq!(hosted(entry, HOSTED_ASK), (2, Vec::new()));
        assert_eq!(hosted(entry, HOSTED_ASK), (0, b"ok".to_vec()));

        // Peer closed after the offer -> next accept answers Gone (3).
        let mut eof = Buffer {
            data: std::ptr::null_mut(),
            len: 0,
            capacity: 0,
        };
        let gone =
            unsafe { hirsel_core_place_link_accept(context, entry, 1 << 16, &raw mut eof, 0) };
        assert_eq!((gone.status, gone.error, gone.value), (0, IoError::OK, 3));
        0
    }

    let execution = Execution::contained();
    grants_ok.bind_factory(&execution)?.ready(&execution)?;
    assert_eq!(
        unsafe { run_contained_worker(&execution, &config_ok, accept_only_entry) },
        Ok(0)
    );
    hosted_peer.join().expect("hosted peer")?;

    // 2. A run without `accepts_place_links` refuses the places stream at open, and
    //    without a stream refuses op 228 with Unavailable (5).
    let (unused_stream, _unused_peer) = UnixStream::pair()?;
    let (_dir_refused, refused) = open_serving_plan(false, Some(unused_stream));
    assert!(refused.is_err());

    let (_dir_no, grants_no) = open_serving_plan(false, None);
    let grants_no = grants_no.expect("non-accepting run opens without places stream");
    let config_no = grants_no.config();

    unsafe extern "C" fn non_accepting_entry(
        context: *mut Context,
        _config: *const Config,
        _result: *mut MainResult,
    ) -> u8 {
        let mut out = Buffer {
            data: std::ptr::null_mut(),
            len: 0,
            capacity: 0,
        };
        let entry =
            unsafe { hirsel_rt_host::runner_bindings::hirsel_core_serving_entry(context, 4) };
        assert_ne!(entry, 0);
        let outcome =
            unsafe { hirsel_core_place_link_accept(context, entry, 1 << 16, &raw mut out, 0) };
        assert_eq!(
            (outcome.status, outcome.error, outcome.value),
            (0, IoError::OK, 5)
        );
        assert_eq!(out.len, 0);
        0
    }

    let execution = Execution::contained();
    grants_no.bind_factory(&execution)?.ready(&execution)?;
    assert_eq!(
        unsafe { run_contained_worker(&execution, &config_no, non_accepting_entry) },
        Ok(0)
    );

    // 3. Under recording the hosted request answers Unavailable (5) and nothing reaches
    //    the stream; the peer answers any frame it does receive so a send fails the run.
    #[cfg(feature = "record")]
    {
        use std::io::Read;
        let taped = crate::tape::test_taped_provider();
        let (stream, mut peer) = UnixStream::pair()?;
        let (_dir_taped, grants_taped) = open_serving_plan(true, Some(stream));
        let grants_taped = grants_taped.expect("accept-only run admits places stream");
        let mut config_taped = grants_taped.config();
        config_taped.provider = &raw const taped;
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let finished = done.clone();
        peer.set_read_timeout(Some(std::time::Duration::from_millis(50)))?;
        let received = std::thread::spawn(move || -> std::io::Result<usize> {
            let mut seen = Vec::new();
            let mut chunk = [0; 64];
            loop {
                let read = match peer.read(&mut chunk) {
                    Ok(read) => read,
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        0
                    }
                    Err(error) => return Err(error),
                };
                if read == 0 && finished.load(std::sync::atomic::Ordering::Acquire) {
                    return Ok(seen.len());
                }
                seen.extend_from_slice(&chunk[..read]);
                if read != 0 && seen.len() == 8 + HOSTED_ASK.len() {
                    peer.write_all(&[1, 0, 0, 0, 0, 0, 0, 0, 0])?;
                }
            }
        });

        unsafe extern "C" fn recorded_entry(
            context: *mut Context,
            _config: *const Config,
            _result: *mut MainResult,
        ) -> u8 {
            let entry =
                unsafe { hirsel_rt_host::runner_bindings::hirsel_core_serving_entry(context, 4) };
            assert_ne!(entry, 0);
            let ask = View {
                data: HOSTED_ASK.as_ptr(),
                len: HOSTED_ASK.len(),
            };
            let mut reply = Buffer {
                data: std::ptr::null_mut(),
                len: 0,
                capacity: 0,
            };
            let outcome = unsafe {
                hirsel_core_place_hosted(context, entry, &raw const ask, &raw mut reply, 0)
            };
            assert_eq!(
                (outcome.status, outcome.error, outcome.value, reply.len),
                (0, IoError::OK, 5, 0)
            );
            0
        }

        let execution = Execution::contained();
        grants_taped.bind_factory(&execution)?.ready(&execution)?;
        assert_eq!(
            unsafe { run_contained_worker(&execution, &config_taped, recorded_entry) },
            Ok(0)
        );
        done.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(received.join().expect("recording peer")?, 0);
    }
    Ok(())
}

#[test]
fn packed_starts_bind_only_their_own_typed_entry_rights() {
    use hirsel_core_net::{CredGrant, SecretGrant, secret_rights::*};
    use hirsel_rt_host::secret::rights::EntryRights;
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let plan = LaunchPlan {
        parameters: vec![
            LaunchParameter {
                name: "key".into(),
                index: 0,
                binding: LaunchBinding::Secret(Some(
                    SecretGrant::new("key", "sealed:app", "tls_serve").unwrap(),
                )),
            },
            LaunchParameter {
                name: "environment_key".into(),
                index: 1,
                binding: LaunchBinding::Secret(Some(
                    SecretGrant::new("environment_key", "env:PATH", "tls_serve").unwrap(),
                )),
            },
            LaunchParameter {
                name: "aws".into(),
                index: 0,
                binding: LaunchBinding::Cred(Some(
                    CredGrant::new("aws", "sealed:app_aws", "kdf").unwrap(),
                )),
            },
        ],
        net_rules: vec![],
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    let start = |byte: u8, cred_index| {
        let records = [
            SecretRight {
                label: label(ENTRY_SECRET, 0),
                policy: "tls_serve".into(),
                material: vec![byte; 32].into(),
            },
            SecretRight {
                label: label(ENTRY_SECRET, 1),
                policy: "tls_serve".into(),
                material: vec![byte + 1; 32].into(),
            },
            SecretRight {
                label: label(ENTRY_CRED, cred_index),
                policy: "kdf".into(),
                material: b"fixture credential".to_vec().into(),
            },
        ];
        let (reader, writer) = pipe().unwrap();
        std::fs::File::from(writer)
            .write_all(&encode(&records).unwrap())
            .unwrap();
        let (entries, seat) = EntryRights::receive(reader, false).unwrap();
        let scope = ExecutionScope {
            workdir: std::fs::File::open(dir.path()).unwrap().into(),
            assets: None,
            args: vec![],
            launch: Metadata::source("test", 1, false),
            stdout: None,
            stderr: None,
            serving: None,
        };
        ExecutionGrants::open_serving(&plan, scope, seat, Default::default(), None, entries)
    };
    let first = start(17, 0).unwrap();
    assert!(
        matches!(start(51, 1), Err(ExecutionRefusal::Startup(error)) if error.kind() == io::ErrorKind::PermissionDenied)
    );
    let second = start(34, 0).unwrap();
    for (grants, expected) in [(&first, 17), (&second, 34)] {
        let config = grants.config();
        // SAFETY: the live Execution owns these published grant handles.
        let table =
            unsafe { std::slice::from_raw_parts(config.capabilities, config.capabilities_len) };
        let mut secrets = table.iter().filter(|row| row.is(GrantKind::Secret));
        assert!(table.iter().any(|row| row.is(GrantKind::Cred)));
        for material in [expected, expected + 1] {
            let row = secrets.next().unwrap();
            let secret = unsafe { &*(row.handle as *const hirsel_rt_host::secret::Granted) };
            assert_eq!(&secret.secret.bytes.as_ref().unwrap()[..], &[material; 32]);
        }
    }
}

#[test]
fn packed_prepare_takes_only_its_control_once() {
    use hirsel_rt_host::entry::ServingExecution as _;
    use hirsel_rt_host::runner_bindings::{hirsel_core_prepare_session, hirsel_core_serving_entry};
    use hirsel_rt_kernel::run_stop::{Execution, run_contained_worker};
    let dir = tempfile::tempdir().unwrap();
    let plan = LaunchPlan {
        parameters: vec![LaunchParameter {
            index: 0,
            name: "snapshot".into(),
            binding: LaunchBinding::Dir(Some("snapshot".into())),
        }],
        net_rules: vec![],
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    let (control, _peer) = UnixStream::pair().unwrap();
    let launch = Metadata::embedded(Some([1; 32]), "test", 16, false)
        .with_launch_identity(Some([2; 32]), true)
        .with_prepare([3; 16], [1; 32], Vec::new());
    let grants = ExecutionGrants::open_prepare(
        &plan,
        PrepareScope {
            args: vec![],
            launch,
            stdout: std::fs::File::create(dir.path().join("stdout"))
                .unwrap()
                .into(),
            stderr: std::fs::File::create(dir.path().join("stderr"))
                .unwrap()
                .into(),
            control,
            places: None,
            export: dir.path().into(),
        },
        Default::default(),
    )
    .unwrap();
    let execution = Execution::contained();
    assert!(grants.bind_factory(&execution).is_err());
    execution
        .install_serving_startup(grants.serving_startup().unwrap())
        .unwrap();
    unsafe extern "C" fn prepare(
        ctx: *mut hirsel_rt_kernel::Context,
        _: *const hirsel_rt_kernel::process::Config,
        _: *mut hirsel_rt_kernel::process::MainResult,
    ) -> u8 {
        unsafe {
            u8::from(
                hirsel_core_serving_entry(ctx, 4) != 0
                    || hirsel_core_prepare_session(ctx) == 0
                    || hirsel_core_prepare_session(ctx) != 0,
            )
        }
    }
    assert_eq!(
        unsafe { run_contained_worker(&execution, &grants.config(), prepare) },
        Ok(0)
    );
}
