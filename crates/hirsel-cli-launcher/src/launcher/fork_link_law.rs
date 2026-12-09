/// G-103 C7, C8 and L9 (fleet.md "Fork links"): a scoped Bucket found dispatch that this
/// host can never serve is answered with its digest alone (terminal Unsupported) before any
/// offer: under tape, and when the host's custody is another tenant's. A dispatch the host
/// can serve but whose helper is not yet connected is answered empty (retried), not the
/// digest. No case offers a fork link.
#[test]
fn fork_dispatch_unsupported_before_any_offer() {
    const LAW: &str = "launcher::laws::fork_dispatch_unsupported_before_any_offer";
    const CASE: &str = "HIRSEL_LAW_FORK_DISPATCH_CASE";
    let Some(case) = std::env::var_os(CASE) else {
        // Each case runs isolated: tape is the driver's environment, and the sealed vault
        // must never touch the user's host key.
        for (case, recorded) in [("recorded", true), ("foreign", false), ("served", false)] {
            let dir = tempfile::tempdir_in("/tmp").unwrap();
            let xdg = dir.path().join("xdg");
            fs::create_dir_all(&xdg).unwrap();
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", LAW, "--nocapture"])
                .env(CASE, case)
                .env("HIRSEL_LAW_FORK_DISPATCH_ROOT", dir.path())
                .env("XDG_CONFIG_HOME", &xdg)
                .env_remove("HIRSEL_RECORD")
                .env_remove("HIRSEL_RECORD_ID")
                .env_remove("HIRSEL_REPLAY");
            if recorded {
                command.env("HIRSEL_RECORD", dir.path().join("tape"));
            }
            let status = command.status().unwrap();
            assert!(
                status.success(),
                "fork dispatch case {case} failed: {status}"
            );
        }
        return;
    };
    let case = case.to_string_lossy().into_owned();
    let root = PathBuf::from(std::env::var_os("HIRSEL_LAW_FORK_DISPATCH_ROOT").unwrap());
    let state = super::private_dir(root.join("state")).unwrap();
    let vault = crate::sealed_store::Vault::at(&state);
    vault.init([7u8; 32]).unwrap();
    crate::operator_cli::store_custody::custody_init(&state, "deploy-a", "acme", &[], false)
        .unwrap();
    let mut launcher = Launcher::new(&state, Leader, || Ok(images(&root, &[]))).unwrap();
    launcher.supervisor.bucket = Some(super::seat::Credentials::Sealed("fleet_bucket".into()));
    // A configured helper that never started, so no transfer can go out.
    launcher.supervise_journal(
        root.join("no-helper"),
        super::journal::Config::fixture(),
        state.clone(),
    );
    let class = |tail: u8| Group {
        name: format!("caaaaaaaa{}", (tail as char).to_string().repeat(32)),
        incarnation: 3,
    };
    let (source, target) = (class(b'b'), class(b'c'));
    let tag: [u8; 16] = {
        use sha2::{Digest, Sha256};
        Sha256::digest(target.name.as_bytes())[..16]
            .try_into()
            .unwrap()
    };
    let attempt = Attempt {
        hi: u64::from_le_bytes(tag[..8].try_into().unwrap()),
        lo: u64::from_le_bytes(tag[8..].try_into().unwrap()),
    };
    let mut job = tag.to_vec();
    job.extend(target.incarnation.to_le_bytes());
    job.extend(b"plan");
    let tenant = if case == "foreign" { "other" } else { "acme" };
    let events = launcher.ask_request(Request::FoundBucketFork(BucketFounderRequest {
        source: Child {
            group: source,
            role: Role::Serving(1),
        },
        target,
        attempt,
        generation: 5,
        parent: 17,
        place: 18,
        tenant: tenant.into(),
        image: b"i".to_vec(),
        keys: vec!["head".into()],
        job: job.clone(),
    }));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::ForkLinkOffered(..))),
        "{case}: a fork link was offered: {events:?}"
    );
    let answers: Vec<&Vec<u8>> = events
        .iter()
        .filter_map(|e| match e {
            Event::BucketForkFounded(a, 5, 18, answer) if *a == attempt => Some(answer),
            _ => None,
        })
        .collect();
    let digest = {
        use sha2::{Digest, Sha256};
        Sha256::digest(&job).to_vec()
    };
    let want = if case == "served" { Vec::new() } else { digest };
    assert_eq!(answers, vec![&want], "{case}: {events:?}");
}
