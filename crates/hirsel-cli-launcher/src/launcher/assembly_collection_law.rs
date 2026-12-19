use super::{beside_publication, cached_assembly};
use crate::launcher::{
    Admission, Launcher,
    Lifecycle::Leader,
    laws::Rig,
    objects::AssembledArtifact,
    session::{Event, Failure, Request},
    stores::Stores,
};
use hirsel_code_admission::AssemblyRecord;
use hirsel_core_driver::test_fixtures::admission::limits;
use hirsel_core_ids::ContentHash;
use std::{fs, time::Duration};

#[test]
fn publication_uses_the_resolved_host_image_allowance() {
    use super::{ServingExecutor, check_image_bytes};
    use crate::launch_settings::{Assignments, HostPolicy, PLACE_IMAGE_BYTES};

    let policy = |limit: u64| {
        let mut settings = Assignments::default();
        settings
            .insert(&format!("host.places.image_bytes={limit}"))
            .unwrap();
        let host = HostPolicy::resolve(&mut settings, None).unwrap();
        settings.finish().unwrap();
        host
    };
    let strict = policy(64 << 20);
    let default = HostPolicy::default();
    let raised = policy(192 << 20);
    for form in [
        ServingExecutor::Packed,
        ServingExecutor::Dedicated("approved Room"),
    ] {
        for actual in [107_588_232, 110_050_088] {
            let check = |host: HostPolicy| {
                check_image_bytes(form, actual, host.place_image_bytes, std::io::sink())
            };
            assert_eq!(check(strict), Err(Failure::ImageFull(64 << 20)));
            assert_eq!(check(raised), Ok(()));
            let expected = PLACE_IMAGE_BYTES.default.unwrap();
            assert_eq!(
                check(default),
                if expected >= actual {
                    Ok(())
                } else {
                    Err(Failure::ImageFull(expected))
                }
            );
        }
    }
}

#[test]
fn publication_image_refusal_reports_stage_and_exact_lengths() {
    use super::{ServingExecutor, check_image_bytes};

    for (executor, stage) in [
        (ServingExecutor::Packed, "packed module"),
        (
            ServingExecutor::Dedicated("approved Room"),
            "dedicated executable",
        ),
    ] {
        let mut diagnostic = Vec::new();
        let limit = 64 << 20;
        check_image_bytes(executor, limit, limit, &mut diagnostic).unwrap();
        assert!(diagnostic.is_empty());
        assert_eq!(
            check_image_bytes(executor, limit + 1, limit, &mut diagnostic),
            Err(Failure::ImageFull(limit))
        );
        assert_eq!(
            String::from_utf8(diagnostic).unwrap(),
            format!(
                "hirsel launcher: publication refused during {stage} assembly (ImageBytes, actual 67108865 bytes, allowed 67108864 bytes by host.places.image_bytes)\n"
            )
        );
        assert_eq!(
            check_image_bytes(executor, limit + 1, limit, &mut [][..]),
            Err(Failure::ImageFull(limit))
        );
    }
}

#[test]
fn cached_assembly_survives_collection_until_it_can_be_reserved() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let compiler = hirsel_compiler_id::IDENTITY;
    let stores = Stores::open(compiler, state, Duration::from_secs(86400)).unwrap();
    let records = stores.records();
    let admission = Admission::open(
        compiler,
        state,
        records.clone(),
        limits(),
        1 << 20,
        Default::default(),
    )
    .unwrap();
    let launcher = Launcher::new(state, Leader, || Ok(stores)).unwrap();
    let mut rig = Rig { dir, launcher };
    rig.launcher.admit_with(admission).unwrap();
    let ad = rig.launcher.admitting.as_ref().unwrap().admission();

    let bytes = b"module selected for a new attempt";
    let recipe = hirsel_core_ir::release_recipe::ObjectRef {
        hash: ContentHash([7; 32]),
        len: 0,
    };
    let toolchain = ContentHash([8; 32]);
    let record = AssemblyRecord::new_packed(
        recipe,
        toolchain,
        hirsel_code_admission::limits::control_limits().decoded_bytes as u64,
        bytes,
    );
    let module = records.module_path(record.identity);
    records
        .put_assembly(&record, AssembledArtifact::Packed(bytes))
        .unwrap();
    assert_eq!(rig.ask(Request::CollectBegin), [Event::Fenced]);
    let mut collected = false;

    let (selected, publishing) = cached_assembly(&ad.publish, || {
        let hit =
            records.find_cached(recipe.hash, toolchain, ContentHash::default(), false, true)?;
        if let Ok(available) = ad.publish.try_lock() {
            drop(available);
            assert!(matches!(
                rig.ask(Request::Collect(vec![])).as_slice(),
                [Event::Collected(_)]
            ));
            collected = true;
        }
        Ok(hit)
    })
    .unwrap()
    .unwrap();
    assert_eq!(selected.identity, record.identity);
    assert_eq!(
        fs::read(&module).expect("cache hit disappeared before reservation"),
        bytes
    );
    drop(publishing);

    if collected {
        assert_eq!(rig.ask(Request::CollectBegin), [Event::Fenced]);
    }
    assert_eq!(rig.ask(Request::Collect(vec![])), [Event::Collected(2)]);
    assert!(!module.exists());
}

#[test]
fn assembly_runs_while_the_admitted_objects_publish() {
    let (built, publishing_waits) = std::sync::mpsc::channel();
    let answer = beside_publication(
        move || {
            publishing_waits
                .recv_timeout(Duration::from_secs(30))
                .map_err(|_| Failure::Unassembled("publication waited alone".into()))
        },
        move || {
            built.send(()).unwrap();
            7
        },
    );
    assert_eq!(answer, Ok(7));
}

#[test]
fn a_failed_publication_refuses_a_finished_assembly() {
    let refusal = Failure::Unassembled("store refused the recipe".into());
    let failed = refusal.clone();
    assert_eq!(beside_publication(move || Err(failed), || 7), Err(refusal));
}

#[test]
fn post_link_executable_commit_streams_phase_samples_and_publishes_without_heap_copy() {
    use super::commit_assembled_executable;
    use crate::launcher::admit::Note;
    use std::time::Instant;

    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let compiler = hirsel_compiler_id::IDENTITY;
    let stores = Stores::open(compiler, state, Duration::from_secs(86400)).unwrap();
    let records = stores.records();
    let admission = Admission::open(
        compiler,
        state,
        records.clone(),
        limits(),
        1 << 20,
        Default::default(),
    )
    .unwrap();

    let staging = tempfile::tempdir_in(state.join("assemble")).unwrap();
    let staged = staging.path().join("image");
    let payload = vec![0xa5u8; 512 * 1024 + 7];
    fs::write(&staged, &payload).unwrap();
    let recipe = hirsel_core_ir::release_recipe::ObjectRef {
        hash: ContentHash([0x21; 32]),
        len: 0,
    };
    let mut hasher = hirsel_core_ids::sha256::Sha256Writer::default();
    std::io::Write::write_all(&mut hasher, &payload).unwrap();
    let digest = ContentHash(hasher.finish());
    let record = AssemblyRecord::with_digest(
        recipe,
        ContentHash([0x22; 32]),
        ContentHash([0x23; 32]),
        1 << 20,
        digest,
        false,
    );

    let (committed, samples) = hirsel_core_driver::testing::assembly_memory::collect(|| {
        let probe = hirsel_core_driver::assembly_memory::Probe::enabled().unwrap();
        commit_assembled_executable(
            &admission,
            &record,
            &staged,
            Instant::now() + Duration::from_secs(300),
            &|phase, bytes| probe.sample(phase, 0, bytes),
            || Ok(Default::default()),
            || {},
            |record, hub_image, description| {
                Ok(Note::Assembled {
                    id: 1,
                    attempt: crate::launcher::laws::attempt(1),
                    recovered: None,
                    hub_image,
                    description,
                    key: record.identity.0,
                    digest: record.digest.0.to_vec(),
                    fetch: 0,
                    assembly: 0,
                    work: Default::default(),
                    publish: None,
                })
            },
        )
    });
    let (note, _guard) = committed.unwrap();
    assert!(matches!(note, Note::Assembled { .. }));
    let phases: Vec<&str> = samples.iter().map(|s| s.phase).collect();
    assert_eq!(
        phases,
        vec![
            "post-link",
            "describe",
            "publish-lock",
            "put-assembly",
            "note",
            "assembled"
        ]
    );
    for sample in &samples {
        assert_eq!(sample.decoded_body_bytes_retained, payload.len() as u64);
    }
    records.open_image(record.digest).unwrap();
}
