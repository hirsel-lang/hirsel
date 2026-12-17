use super::*;
use std::sync::Arc;

#[test]
fn state_reopens_with_an_escaped_store_path_at_the_host_limit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let server = root.join("server");
    fs::create_dir(&server).unwrap();
    let mut store = root.join("store");
    fs::create_dir(&store).unwrap();

    let longest = libc::PATH_MAX as usize - 1;
    let mut remaining = longest - store.as_os_str().len();
    for parts in (1..=remaining.div_ceil(256)).rev() {
        let bytes = remaining / parts;
        store.push("\u{1}".repeat(bytes - 1));
        fs::create_dir(&store).unwrap();
        remaining -= bytes;
    }
    assert_eq!(store.as_os_str().len(), longest);
    let image = ImageRef {
        root_limit: 65536,
        number: u64::MAX,
        identity: [0xff; 32],
        build: None,
    };
    let directory = Directory::open(&server, Some(&store), false, None).unwrap();
    directory
        .save(&Locator {
            active: Some(image),
            ..Locator::default()
        })
        .unwrap();
    drop(directory);

    let reopened = Directory::open(&server, Some(&store), false, None).unwrap();
    let found = reopened.load().unwrap().active.unwrap();
    assert_eq!(
        (found.number, found.identity),
        (image.number, image.identity)
    );
}

/// An App session's Place members share one Catalog with a Place for each, and each
/// holds its own dev state, whether or not they serve the same package. A member is found
/// by its package directory unless another member serves the same package.
#[test]
fn app_members_share_one_catalog_and_hold_their_own_state() {
    for (packages, shared) in [(["svc", "svc"], true), (["alpha", "beta"], false)] {
        let temp = tempfile::tempdir().unwrap();
        let workspace = temp.path().canonicalize().unwrap();
        let servers = packages.map(|package| workspace.join(package));
        for server in &servers {
            fs::create_dir_all(server).unwrap();
        }
        let home =
            Arc::new(AppHome::open(&workspace, "app", AppAccess::Dev { fresh: false }).unwrap());
        let shares = super::super::packed::AppMember::allocate(
            &home,
            &[("alpha", &servers[0]), ("beta", &servers[1])],
        );
        let [first, second] = [0, 1].map(|n| {
            Directory::open_in(&shares[n].root, &servers[n], None, false, None)
                .unwrap_or_else(|error| panic!("{packages:?} {n}: {error}"))
        });
        assert_ne!(first.store, second.store, "{packages:?}");
        assert!(Arc::ptr_eq(&shares[0].catalog, &shares[1].catalog));
        assert_eq!(shares[0].catalog.places(), 2);
        assert_eq!(shares[0].catalog.state(&first), home.catalog());
        assert_eq!(shares[1].catalog.state(&second), home.catalog());
        assert_ne!(shares[0].control, shares[1].control, "{packages:?}");
        for (share, server) in shares.iter().zip(&servers) {
            assert_eq!(share.control == *server, !shared, "{packages:?}");
        }
    }
}

/// A member's dev state follows its key, not the order members open in.
#[test]
fn app_member_state_survives_a_reordered_restart() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().canonicalize().unwrap();
    let server = workspace.join("svc");
    fs::create_dir(&server).unwrap();
    let image = |number| ImageRef {
        root_limit: 65536,
        number,
        identity: [number as u8; 32],
        build: None,
    };
    let home = AppHome::open(&workspace, "app", AppAccess::Dev { fresh: false }).unwrap();
    for (number, member) in [(1, "alpha"), (2, "beta")] {
        let directory =
            Directory::open_in(&home.member(member), &server, None, false, None).unwrap();
        directory
            .save(&Locator {
                active: Some(image(number)),
                ..Locator::default()
            })
            .unwrap();
    }
    drop(home);

    let home = AppHome::open(&workspace, "app", AppAccess::Dev { fresh: false }).unwrap();
    for (number, member) in [(2, "beta"), (1, "alpha")] {
        let directory =
            Directory::open_in(&home.member(member), &server, None, false, None).unwrap();
        let found = directory.load().unwrap().active.unwrap();
        assert_eq!(found.number, number, "{member}");
    }
}

#[test]
fn a_second_session_of_a_running_app_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().canonicalize().unwrap();
    let _running = AppHome::open(&workspace, "app", AppAccess::Dev { fresh: false }).unwrap();
    assert!(AppHome::open(&workspace, "app", AppAccess::Dev { fresh: false }).is_err());
    AppHome::open(&workspace, "other", AppAccess::Dev { fresh: false }).unwrap();
}

#[test]
fn fresh_discards_only_the_owned_catalog_and_its_seal() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().canonicalize().unwrap();
    let open = |key, access| AppHome::open(&workspace, key, access);
    let first = open("first", AppAccess::Init).unwrap().catalog();
    let second = open("second", AppAccess::Init).unwrap().catalog();
    for state in [&first, &second] {
        let sealed = crate::launcher::private_dir(state.join("sealed")).unwrap();
        crate::launcher::private_dir(sealed.join("values")).unwrap();
        fs::write(sealed.join("host"), b"keep").unwrap();
    }
    let fresh = || open("first", AppAccess::Dev { fresh: true });
    let saved = workspace.join("saved");
    fs::rename(&first, &saved).unwrap();
    fs::rename(&second, &first).unwrap();
    assert!(fresh().is_err());
    assert_eq!(fs::read(first.join("sealed/host")).unwrap(), b"keep");
    fs::rename(&first, &second).unwrap();
    fs::rename(&saved, &first).unwrap();
    drop(fresh().unwrap());
    assert!(!first.join("sealed").exists());
    assert!(open("first", AppAccess::Existing).is_err());
    assert_eq!(fs::read(second.join("sealed/host")).unwrap(), b"keep");
}

#[test]
fn addresses_file_propagates_non_not_found_unlink_errors_and_cleans_up_on_drop() {
    let temp = tempfile::tempdir().unwrap();

    let path = temp.path().join("addresses.json");
    let receipt = AddressesFile::write(path.clone(), &serde_json::json!({"pid": 1})).unwrap();
    assert!(path.is_file());
    receipt.remove().unwrap();
    assert!(!path.exists());

    let receipt = AddressesFile::write(path.clone(), &serde_json::json!({"pid": 2})).unwrap();
    fs::remove_file(&path).unwrap();
    receipt.remove().unwrap();

    let receipt = AddressesFile::write(path.clone(), &serde_json::json!({"pid": 3})).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let error = receipt.remove().unwrap_err();
    assert_ne!(error.kind(), io::ErrorKind::NotFound, "{error}");
    fs::remove_dir(&path).unwrap();

    let drop_path = temp.path().join("dropped.json");
    {
        let _receipt =
            AddressesFile::write(drop_path.clone(), &serde_json::json!({"pid": 4})).unwrap();
        assert!(drop_path.is_file());
    }
    assert!(!drop_path.exists());
}

#[test]
fn retiring_an_old_store_unlinks_its_runtime_supervisor_lock() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let server = root.join("server");
    fs::create_dir(&server).unwrap();
    let runtime = hirsel_host_tools::runtime_directory("hirsel-dev").unwrap();

    let first = Directory::open(&server, None, false, None).unwrap();
    let store1 = first.store.clone();
    let (dev1, ino1) = id(&first.store_dir).unwrap();
    let lock1 = runtime.join(format!("{dev1}-{ino1}.lock"));
    assert!(lock1.is_file());
    drop(first);

    let second = Directory::open(&server, None, true, None).unwrap();
    let (dev2, ino2) = id(&second.store_dir).unwrap();
    let lock2 = runtime.join(format!("{dev2}-{ino2}.lock"));
    drop(second);

    let reopened = Directory::open(&server, None, false, Some(&[])).unwrap();
    let store1_gone = !store1.exists();
    let lock1_gone = !lock1.exists();
    drop(reopened);
    let _ = fs::remove_file(&lock1);
    let _ = fs::remove_file(&lock2);
    assert!(store1_gone, "retired store directory should be removed");
    assert!(
        lock1_gone,
        "retiring store {} should unlink {}",
        store1.display(),
        lock1.display()
    );
}

#[test]
fn store_retirement_errors_are_reported_not_swallowed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let server = root.join("server");
    fs::create_dir(&server).unwrap();
    let runtime = hirsel_host_tools::runtime_directory("hirsel-dev").unwrap();

    let first = Directory::open(&server, None, false, None).unwrap();
    let store1 = first.store.clone();
    let (dev1, ino1) = id(&first.store_dir).unwrap();
    let lock1 = runtime.join(format!("{dev1}-{ino1}.lock"));
    drop(first);

    let second = Directory::open(&server, None, true, None).unwrap();
    let (dev2, ino2) = id(&second.store_dir).unwrap();
    let lock2 = runtime.join(format!("{dev2}-{ino2}.lock"));
    drop(second);

    fs::create_dir(store1.join("LOCK")).unwrap();
    let mut reported = Vec::new();
    let reopened = Directory::open_reporting(
        &server.join(".hirsel-dev"),
        &server,
        None,
        false,
        Some(&[]),
        |path, error| {
            reported.push((path.to_path_buf(), error.kind()));
        },
    )
    .unwrap();
    drop(reopened);
    let _ = fs::remove_file(&lock1);
    let _ = fs::remove_file(&lock2);
    assert_eq!(reported.len(), 1, "expected one retirement error");
    assert_eq!(reported[0].0, store1);
    assert_ne!(reported[0].1, io::ErrorKind::NotFound);
}

#[test]
fn reopening_dev_directory_sweeps_orphan_generations_and_keeps_referenced_ones() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let server = root.join("server");
    fs::create_dir(&server).unwrap();
    let runtime = hirsel_host_tools::runtime_directory("hirsel-dev").unwrap();

    let dir = Directory::open(&server, None, false, None).unwrap();
    let (dev1, ino1) = id(&dir.store_dir).unwrap();
    let lock1 = runtime.join(format!("{dev1}-{ino1}.lock"));
    let gen_dir = dir.root.join("gen");
    for n in 1..=4 {
        fs::create_dir_all(gen_dir.join(n.to_string())).unwrap();
        fs::write(dir.image(n), b"img").unwrap();
    }
    let image = |number| ImageRef {
        number,
        identity: [number as u8; 32],
        root_limit: 65536,
        build: None,
    };
    dir.save(&Locator {
        active: Some(image(2)),
        pending: Some(Pending {
            old: Some(image(1)),
            predecessor: [1; 32],
            new: image(3),
            store: (1, 2),
            installed: None,
        }),
        ..Locator::default()
    })
    .unwrap();
    drop(dir);

    let reopened = Directory::open(&server, None, false, None).unwrap();
    let keep_ok =
        gen_dir.join("1").exists() && gen_dir.join("2").exists() && gen_dir.join("3").exists();
    let orphan_gone = !gen_dir.join("4").exists();
    let dropped = reopened.allocate().unwrap();
    let dropped_num = dropped.number();
    fs::write(dropped.path(), b"interrupted").unwrap();
    drop(dropped);
    let dropped_gone = !gen_dir.join(dropped_num.to_string()).exists();
    let kept = reopened.allocate().unwrap();
    let kept_num = kept.number();
    fs::write(kept.path(), b"served").unwrap();
    kept.keep();
    let kept_present = gen_dir.join(kept_num.to_string()).exists();
    reopened.prune_superseded(&[Some(1), Some(2), Some(3)], kept_num);
    let pruned_ok = !gen_dir.join("1").exists()
        && !gen_dir.join("2").exists()
        && !gen_dir.join("3").exists()
        && gen_dir.join(kept_num.to_string()).exists();
    drop(reopened);

    let fresh = Directory::open(&server, None, true, None).unwrap();
    let (dev2, ino2) = id(&fresh.store_dir).unwrap();
    let lock2 = runtime.join(format!("{dev2}-{ino2}.lock"));
    let fresh_swept = !gen_dir.join(kept_num.to_string()).exists();
    drop(fresh);
    let _ = fs::remove_file(&lock1);
    let _ = fs::remove_file(&lock2);

    assert!(keep_ok, "referenced active/pending generations must remain");
    assert!(orphan_gone, "unreferenced gen/4 should be swept on reopen");
    assert!(dropped_gone, "unkept Generation must discard on drop");
    assert!(kept_present, "kept Generation must stay on disk");
    assert!(pruned_ok, "superseded generations must be pruned");
    assert!(fresh_swept, "fresh reopen should sweep abandoned gen/*");
}

#[test]
fn fresh_open_with_sources_retires_prior_generations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let server = root.join("server");
    fs::create_dir(&server).unwrap();
    let runtime = hirsel_host_tools::runtime_directory("hirsel-dev").unwrap();

    let first = Directory::open(&server, None, false, Some(&[])).unwrap();
    let store1 = first.store.clone();
    let (dev1, ino1) = id(&first.store_dir).unwrap();
    let lock1 = runtime.join(format!("{dev1}-{ino1}.lock"));
    drop(first);

    let second = Directory::open(&server, None, true, Some(&[])).unwrap();
    let store2 = second.store.clone();
    let (dev2, ino2) = id(&second.store_dir).unwrap();
    let lock2 = runtime.join(format!("{dev2}-{ino2}.lock"));
    let store1_gone = !store1.exists();
    let lock1_gone = !lock1.exists();
    drop(second);

    let third = Directory::open(&server, None, true, Some(&[])).unwrap();
    let (dev3, ino3) = id(&third.store_dir).unwrap();
    let lock3 = runtime.join(format!("{dev3}-{ino3}.lock"));
    let store2_gone = !store2.exists();
    let lock2_gone = !lock2.exists();
    drop(third);

    let _ = fs::remove_file(&lock1);
    let _ = fs::remove_file(&lock2);
    let _ = fs::remove_file(&lock3);
    assert!(
        store1_gone,
        "--fresh should retire prior store generation 1"
    );
    assert!(
        lock1_gone,
        "--fresh should unlink prior store 1 supervisor lock"
    );
    assert!(
        store2_gone,
        "second --fresh should retire prior store generation 2"
    );
    assert!(
        lock2_gone,
        "second --fresh should unlink prior store 2 supervisor lock"
    );
}

#[test]
fn supplied_store_overlapping_shared_compiler_store_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let server = root.join("server");
    fs::create_dir(&server).unwrap();
    let shared = hirsel_config_schema::user_config::compiler_store().unwrap();
    let error = Directory::open(&server, Some(&shared), false, None)
        .err()
        .expect("overlapping the shared compiler store must be refused");
    assert!(error.to_string().contains("overlaps"), "{error}");
}
