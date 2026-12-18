use super::*;
use std::sync::Arc;

fn compressed_leaf(fixture: &Fixture) -> Vec<u8> {
    let fixture = Fixture::leaf();
    let pair = fixture.recipe.bodies[0];
    let body = &fixture.objects[&ObjectKey {
        kind: ObjectKind::Body,
        hash: pair.body.hash,
    }];
    let annex = &fixture.objects[&ObjectKey {
        kind: ObjectKind::Annex,
        hash: pair.annex.hash,
    }];
    let mut builder = hirsel_core_ir::normal::PackedClosureBuilder::default();
    builder.add_body(pair.body.hash, body, annex).unwrap();
    packed::compress_pack(&builder.encode()).unwrap()
}

#[test]
fn concurrent_pack_readers_share_one_decoded_chunk() {
    let compressed = compressed_leaf(&Fixture::leaf());
    let kind = ObjectKind::Body;
    let hash = kind.hash(&compressed);
    let len = compressed.len() as u64;
    let source = BodySource::bundle(
        [(ObjectKey { kind, hash }, Arc::from(compressed))].into(),
        &[ObjectRef { hash, len }],
    );
    let ready = std::sync::Barrier::new(4);
    let packs = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    ready.wait();
                    source.load_pack(0).unwrap()
                })
            })
            .collect();
        readers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(packs.iter().all(|pack| Arc::ptr_eq(pack, &packs[0])));
    source.clear_pack_cache();
    assert!(!Arc::ptr_eq(&source.load_pack(0).unwrap(), &packs[0]));
}

#[test]
fn dev_request_keeps_verified_bytes_not_decoded_packs_between_phases() {
    let fixture = Fixture::leaf();
    let pair = fixture.recipe.bodies[0];
    let annex = &fixture.objects[&ObjectKey {
        kind: ObjectKind::Annex,
        hash: pair.annex.hash,
    }];
    let compressed = compressed_leaf(&fixture);
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let kind = ObjectKind::Body;
    let object = store.put(kind, &compressed).unwrap();
    let source = BodySource::store_request(store.clone(), None, &[object]);
    let hold = source.hold_request();
    let budget = crate::code_admission::limits::local_budget();
    source
        .read_held(kind, &object, &budget.debit(), |kind, object, budget| {
            read_stored_object(&store, kind, object, budget)
        })
        .unwrap();
    std::fs::remove_file(store.path(kind, object.hash)).unwrap();

    let first = source.load_pack(0).unwrap();
    let weak = Arc::downgrade(&first);
    assert_eq!(
        first.annex_bytes(first.find_body(pair.body.hash).unwrap()),
        annex
    );
    drop(first);
    source.clear_pack_cache();
    assert!(weak.upgrade().is_none(), "phase kept a decoded pack alive");
    let reread = source.load_pack(0).unwrap();
    assert_eq!(
        reread.annex_bytes(reread.find_body(pair.body.hash).unwrap()),
        annex
    );
    drop(hold);
    assert!(matches!(
        source.load_pack(0),
        Err(AdmissionError::Missing(_))
    ));
}

#[test]
fn retained_serve_entry_releases_its_wire_debit() {
    let mut fixture = Fixture::leaf();
    let compressed = compressed_leaf(&fixture);

    let retained_bytes = |fixture: &Fixture| {
        let limits = crate::code_admission::limits::control_limits();
        let budget = budget(&limits, None);
        let held = budget.debit();
        let bytes = fixture.recipe.encode();
        let root = Recipe::hash(&bytes);
        let recipe = Recipe::decode(&bytes, &held).unwrap();
        let listing = listed_objects(root, &recipe, &limits, &held).unwrap();
        let before = held.used_bytes();
        let release = verify_release::<false>(
            root,
            bytes,
            recipe,
            &listing,
            &held,
            &NativeSemantics,
            VerifyCore::Admission,
            None,
            Arc::new(BodySource::none()),
            |kind, object, wire| {
                let bytes = &fixture.objects[&ObjectKey {
                    kind,
                    hash: object.hash,
                }];
                let mut copy = Vec::new();
                wire.reserve(&mut copy, bytes.len())?;
                copy.extend_from_slice(bytes);
                Ok(copy)
            },
        )
        .unwrap();
        let (_, annex) = &release.serve_entry;
        assert_eq!(annex.1.as_deref(), Some(&[][..]));
        held.used_bytes() - before
    };

    let loose = retained_bytes(&fixture);
    let pack = fixture.object(ObjectKind::Body, compressed);
    fixture.recipe.packs.push(pack);
    fixture.recipe.bodies[0].pack = Some(0);
    StreamLaw::new(ChainKind::Retained).measure(&[loose as u64, retained_bytes(&fixture) as u64]);
}

#[test]
fn streaming_verify_bounds_live_decoded_bytes_and_formats_rich_limit_context() {
    publication::debit_limits();
    let Chain {
        fixture,
        one_body_bytes,
        law,
        ..
    } = chain(ChainKind::Loose);
    let count = 40;

    let streaming_cap = one_body_bytes * 12;
    assert!(
        streaming_cap < one_body_bytes * count / 2,
        "test cap must be strictly below monolithic resident decode"
    );
    let store_dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(store_dir.path());
    for (&key, bytes) in &fixture.objects {
        store.put_addressed(key.kind, key.hash, bytes).unwrap();
    }
    let recipe_bytes = fixture.recipe.encode();
    let root = store.put(ObjectKind::Recipe, &recipe_bytes).unwrap().hash;

    let streaming_limits = AdmissionLimits {
        decoded_bytes: streaming_cap,
        ..crate::code_admission::limits::control_limits()
    };
    let verified = admit_local(COMPILER, &store, root, &streaming_limits, &NativeSemantics)
        .expect("streaming verification must fit well below monolithic decode bytes");
    assert_eq!(verified.body_count(), count);

    let too_tight = AdmissionLimits {
        decoded_bytes: one_body_bytes / 2,
        ..crate::code_admission::limits::control_limits()
    };
    let err = admit_local(COMPILER, &store, root, &too_tight, &NativeSemantics)
        .err()
        .expect("sub-single-body budget must refuse");
    let rendered = err.to_string();
    let mut observation = (too_tight.decoded_bytes as u64).to_le_bytes().to_vec();
    observation.extend(root.0);
    observation.extend(rendered.as_bytes());
    law.check(&observation);
}

#[test]
fn an_edited_member_reencodes_only_its_pack_chunk() {
    use crate::code_admission::packed::{edit_items as items, pack_body_bytes};
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let original = items(usize::MAX);
    let (before, initial) = pack_body_bytes(&store, original.clone()).unwrap();
    assert!(before.len() >= 4, "{} chunks", before.len());
    let edited = original
        .iter()
        .position(|(body, ..)| {
            let pack = initial.iter().find(|pair| pair.body == *body).unwrap().pack;
            initial.iter().filter(|pair| pair.pack == pack).count() > 1
        })
        .expect("a shared chunk");
    let (after, assignment) = pack_body_bytes(&store, items(edited)).unwrap();
    let kept = after.iter().filter(|pack| before.contains(pack)).count();
    let mut measurements = vec![before.len() as u64, after.len() as u64, kept as u64];

    let durable = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    for resident in [
        CodeStore::new(durable.path()),
        CodeStore::cache(cache.path()).unwrap(),
    ] {
        let request = crate::working_sets::DevRequest::begin();
        pack_body_bytes(&resident, items(usize::MAX)).unwrap();
        resident.commit().unwrap();
        drop(request);
        let request = crate::working_sets::DevRequest::begin();
        crate::meter::trace::begin();
        let current = items(edited);
        let mut warm_assignment = assignment.clone();
        for pair in &mut warm_assignment {
            pair.pack = Some(u32::MAX);
        }
        let mut rebuilt = Vec::new();
        let warm = packed::pack_bodies_with(
            &resident,
            &mut warm_assignment,
            Default::default(),
            None,
            |body, annex| {
                let (expected, sites, code, bytes) = &current[edited];
                assert_eq!((body, annex), (*expected, *sites));
                rebuilt.push(body);
                Ok((code.clone().into(), bytes.clone()))
            },
        )
        .unwrap();
        assert_eq!(rebuilt, [current[edited].0]);
        let encoded = crate::meter::trace::work("recipe packs encoded");
        let probes = crate::meter::trace::work("recipe pack payload probes");
        let neighbours = crate::meter::trace::work("recipe neighbours unpacked");
        measurements.extend([encoded, probes, neighbours, current.len() as u64]);
        crate::meter::trace::finish();
        drop(request);
        assert_eq!((&warm, &warm_assignment), (&after, &assignment));
    }
    StreamLaw::new(ChainKind::Edited).measure(&measurements);
}

#[test]
fn resident_admission_replays_unchanged_packs_and_keeps_durable_refusals() {
    use crate::code_admission::DevFrames;
    use crate::code_admission::packed::{PackItem, pack_body_bytes};
    use crate::meter::trace;
    use hirsel_core_ir::address::Group;
    use hirsel_core_ir::release_recipe::InlineGroup;
    use hirsel_core_ir::{StaticValue, static_data};

    let Chain {
        fixture,
        mut items,
        entry,
        leaf,
        constant,
        law,
        ..
    } = chain(ChainKind::Resident);
    let mut recipe = fixture.recipe;

    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let publish_packs = |recipe: &mut Recipe, items: &[PackItem]| {
        let mut packs = Vec::new();
        for chunk in items.chunks(10) {
            let (chunk_packs, _) = pack_body_bytes(&store, chunk.to_vec()).unwrap();
            assert_eq!(chunk_packs.len(), 1);
            packs.push((
                chunk_packs[0],
                chunk.iter().map(|item| item.0.hash).collect::<Vec<_>>(),
            ));
        }
        packs.sort_by_key(|(pack, _)| pack.hash);
        for pair in &mut recipe.bodies {
            pair.pack = packs
                .iter()
                .position(|(_, bodies)| bodies.contains(&pair.body.hash))
                .map(|idx| idx as u32);
        }
        recipe.packs = packs.iter().map(|(pack, _)| *pack).collect();
    };
    publish_packs(&mut recipe, &items);
    let claim = constant.unwrap();
    let value_object = |value: &StaticValue| {
        store
            .put(
                ObjectKind::Value,
                &static_data::encode_value_object(claim, value),
            )
            .unwrap()
    };
    recipe.values = vec![value_object(&StaticValue::Bits(5))];
    let put = |recipe: &hirsel_core_ir::release_recipe::Recipe| {
        store
            .put(ObjectKind::Recipe, &recipe.encode())
            .unwrap()
            .hash
    };
    let root = put(&recipe);
    let limits = crate::code_admission::limits::local_admission_limits();
    let compiler = std::cell::Cell::new(COMPILER);
    let cold = |root| {
        admit_local(compiler.get(), &store, root, &limits, &NativeSemantics)
            .map(|v| v.body_count())
            .map_err(|e| format!("{e:?}"))
    };
    let mut frames = DevFrames::default();
    let mut observations = Vec::new();
    let mut resident = |root, measure: bool| {
        trace::begin();
        let verdict = frames
            .admit(compiler.get(), &store, root)
            .map(|v| v.body_count())
            .map_err(|e| format!("{e:?}"));
        let work = [
            "admission packs reused",
            "admission packs decoded",
            "admission packed pairs replayed",
            "admission constant pairs replayed",
        ]
        .map(trace::work);
        if measure {
            observations.extend(work.into_iter().flat_map(u64::to_le_bytes));
        }
        verdict
    };

    assert_eq!(resident(root, true), Ok(40));
    assert_eq!(resident(root, true), Ok(40));

    let mut tampered = recipe.clone();
    tampered.bodies[0].annex.hash.0[0] ^= 1;
    let tampered = put(&tampered);
    let refusal = cold(tampered);
    assert!(refusal.is_err());
    assert_eq!(resident(tampered, false), refusal);
    assert_eq!(resident(root, true), Ok(40));

    // The entry's slot skips a hop to bind the next member's callee: resident
    // admission, holding every body's identity ids, refuses it as cold does.
    let mut misbound = recipe.clone();
    let address_of = |group: &InlineGroup| Group::member_address(group.hash, 0);
    let at = misbound
        .inline_groups
        .iter()
        .position(|group| Some(group.body) == entry)
        .unwrap();
    let Binding::External(first) = misbound.inline_groups[at].slots[0] else {
        unreachable!("the entry calls the first step")
    };
    let skipped = misbound
        .inline_groups
        .iter()
        .position(|group| address_of(group) == first)
        .unwrap();
    let skipped = misbound.inline_groups.remove(skipped);
    let at = misbound
        .inline_groups
        .iter()
        .position(|group| Some(group.body) == entry)
        .unwrap();
    misbound.inline_groups[at].slots[0] = skipped.slots[0].clone();
    misbound
        .bodies
        .retain(|pair| pair.body.hash != skipped.body);
    let kept = items
        .iter()
        .filter(|item| item.0.hash != skipped.body)
        .cloned()
        .collect::<Vec<_>>();
    publish_packs(&mut misbound, &kept);
    misbound.inline_groups[at].hash = Group::hash(&misbound.inline_groups[at].to_group().encode());
    misbound.exports[0].address = address_of(&misbound.inline_groups[at]);
    misbound.inline_groups.sort_by_key(|group| group.hash);
    let misbound = put(&misbound);
    let refusal = cold(misbound);
    assert!(
        refusal
            .as_ref()
            .is_err_and(|e| e.contains("slot identity differs")),
        "{refusal:?}"
    );
    assert_eq!(resident(misbound, false), refusal);
    assert_eq!(resident(root, true), Ok(40));

    let entry_pack = recipe
        .bodies
        .iter()
        .find(|pair| Some(pair.body.hash) == entry)
        .unwrap()
        .pack;
    let index = items
        .iter()
        .position(|item| {
            Some(item.0.hash) != leaf
                && recipe
                    .bodies
                    .iter()
                    .any(|pair| pair.body.hash == item.0.hash && pair.pack != entry_pack)
        })
        .unwrap();
    let mut edit = recipe.clone();
    let mut annex = Annex::read_frame(
        &items[index].3,
        2,
        &hirsel_core_ir::decode::DecodeBudget::fixture().debit(),
    )
    .unwrap();
    annex.0[0].as_mut().unwrap().cold_calls[0] = true;
    items[index].3 = annex.encode().into();
    let annex_ref = ObjectRef {
        hash: ObjectKind::Annex.hash(&items[index].3),
        len: items[index].3.len() as u64,
    };
    assert_ne!(items[index].1, annex_ref);
    items[index].1 = annex_ref;
    publish_packs(&mut edit, &items);

    let wrong_member = put(&edit);
    let refusal = cold(wrong_member);
    assert!(refusal.is_err());
    assert_eq!(resident(wrong_member, false), refusal);
    edit.bodies[index].annex = annex_ref;
    let edited_root = put(&edit);
    assert_eq!(cold(edited_root), Ok(40));
    assert_eq!(resident(edited_root, true), Ok(40));
    assert_eq!(resident(root, true), Ok(40));

    let mut rebound = recipe.clone();
    rebound.values = vec![value_object(&StaticValue::Bits(6))];
    let rebound = put(&rebound);
    let refusal = cold(rebound);
    assert!(refusal.is_err());
    assert_eq!(resident(rebound, true), refusal);
    assert_eq!(resident(root, true), Ok(40));
    compiler.set(hirsel_core_ids::CompilerIdentity::new(
        ContentHash::of_bytes(b"another compiler"),
    ));
    assert_eq!(cold(root), Ok(40));
    assert_eq!(resident(root, true), Ok(40));
    compiler.set(COMPILER);
    assert_eq!(resident(root, true), Ok(40));
    assert_eq!(resident(root, true), Ok(40));

    let entry = recipe
        .bodies
        .iter()
        .find(|pair| Some(pair.body.hash) == entry)
        .unwrap();
    let reused = (0..recipe.packs.len() as u32)
        .find(|&idx| Some(idx) != entry.pack)
        .unwrap();
    let pack = recipe.packs[reused as usize].hash;
    let path = store.path(ObjectKind::Body, pack);
    let mut bytes = std::fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, bytes).unwrap();
    let refusal = cold(root);
    assert_eq!(refusal, Err(format!("{:?}", AdmissionError::Hash(pack))));
    assert_eq!(resident(root, false), refusal);
    law.check(&observations);
}

#[test]
fn resident_admission_rereads_each_cached_loose_object() {
    let fixture = Fixture::leaf();
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    for (&key, bytes) in &fixture.objects {
        store.put_addressed(key.kind, key.hash, bytes).unwrap();
    }
    let root = store
        .put(ObjectKind::Recipe, &fixture.recipe.encode())
        .unwrap()
        .hash;
    let limits = crate::code_admission::limits::local_admission_limits();
    let cold = || {
        admit_local(COMPILER, &store, root, &limits, &NativeSemantics)
            .map(|v| v.body_count())
            .map_err(|e| format!("{e:?}"))
    };
    let mut frames = crate::code_admission::DevFrames::default();
    let mut resident = || {
        frames
            .admit(COMPILER, &store, root)
            .map(|v| v.body_count())
            .map_err(|e| format!("{e:?}"))
    };
    assert_eq!(resident(), Ok(1));
    assert_eq!(resident(), Ok(1));

    for key in fixture.objects.keys() {
        let path = store.path(key.kind, key.hash);
        let original = std::fs::read(&path).unwrap();
        let mut bytes = original.clone();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, bytes).unwrap();
        let refusal = Err(format!("{:?}", AdmissionError::Hash(key.hash)));
        assert_eq!((cold(), resident()), (refusal.clone(), refusal), "{key:?}");

        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, original).unwrap();
        assert_eq!(resident(), Ok(1));
    }
}

#[test]
fn packed_closure_and_inline_groups_collapse_objects_and_bytes_with_exact_refusals() {
    publication::packed_inline();
    use hirsel_core_ir::address::{Group, Member};
    use hirsel_core_ir::normal::PackedClosureBuilder;
    use hirsel_core_ir::release_recipe::InlineGroup;

    let Chain {
        fixture,
        items: mut to_pack,
        one_body_bytes,
        law,
        ..
    } = chain(ChainKind::Packed);
    let count = 40;
    let loose_body_annex_bytes: usize = to_pack
        .iter()
        .map(|(_, _, body, annex)| body.len() + annex.len())
        .sum();
    let total_loose_bytes = loose_body_annex_bytes
        + fixture
            .recipe
            .inline_groups
            .iter()
            .map(|g| g.to_group().encode().len())
            .sum::<usize>();
    let mut recipe = fixture.recipe;
    let store_dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(store_dir.path());
    let (packs, assigned) =
        crate::code_admission::packed::pack_body_bytes(&store, to_pack.clone()).unwrap();
    assert!(recipe.groups.is_empty(), "all 1-member groups are inline");
    assert_eq!(recipe.inline_groups.len(), count);
    assert_eq!(assigned.len(), recipe.bodies.len());
    for (pair, assignment) in recipe.bodies.iter_mut().zip(assigned) {
        assert_eq!((pair.body, pair.annex), (assignment.body, assignment.annex));
        pair.pack = assignment.pack;
    }
    recipe.packs = packs;
    let recipe_bytes = recipe.encode();
    let root = store.put(ObjectKind::Recipe, &recipe_bytes).unwrap().hash;

    let pack_bytes: usize = recipe.packs.iter().map(|p| p.len as usize).sum();
    let total_packed_bytes = recipe_bytes.len() + pack_bytes;
    let sizes = [
        recipe.packs.len(),
        pack_bytes,
        total_packed_bytes,
        loose_body_annex_bytes,
        total_loose_bytes,
    ];
    law.measure(&sizes.map(|size| size as u64));

    let streaming_limits = AdmissionLimits {
        decoded_bytes: one_body_bytes * 12,
        timeout: Some(std::time::Duration::from_secs(30)),
        ..crate::code_admission::limits::control_limits()
    };
    let verified = admit_local(COMPILER, &store, root, &streaming_limits, &NativeSemantics)
        .expect("packed closure admits under streaming decode budget");
    assert_eq!(verified.body_count(), count);
    let no_return = TestSemantics {
        version: 1,
        disabled: Some(EngineTag::Terminator(
            hirsel_core_ir::normal::terminator_tag(&hirsel_core_ir::Terminator::Return(
                hirsel_core_ir::PoolRange::new(0, 0),
            )),
        )),
    };
    for limits in [
        streaming_limits,
        crate::code_admission::limits::local_admission_limits(),
    ] {
        assert!(matches!(
            admit_local_serving(COMPILER, &store, root, &limits, &no_return),
            Err(AdmissionError::Unsupported("engine operation tag"))
        ));
    }
    let _pub_from_verified = crate::native::Publication::from_verified(verified);
    let _pub_open = crate::native::Publication::open(COMPILER, &store, root, &streaming_limits)
        .expect("Publication::open unpacks packed closure");

    use hirsel_code_admission::publication::bundle_key;
    use hirsel_code_admission_host::admit_publication;
    let bundle = export_bundle(COMPILER, &store, root, &streaming_limits, &NativeSemantics)
        .expect("the host exports a checked bundle");
    let key = bundle_key(ObjectKind::Recipe, root);
    let retained = admit_publication(COMPILER, bundle.as_slice(), key, &streaming_limits)
        .expect("the retain helper admits the same bundle");
    assert_eq!(retained.root(), key);
    assert_eq!(retained.len(), recipe.packs.len() + 1);
    retained
        .visit(|key, bytes| {
            let kind = ObjectKind::from_code(key.kind).unwrap();
            assert_eq!(kind.hash(bytes).0, key.digest);
            Ok::<(), std::convert::Infallible>(())
        })
        .unwrap();

    let harness = Harness::new(1 << 24);
    let admitted = harness
        .run(streaming_limits.clone(), &NativeSemantics, |peer| {
            send_release(peer, &store, root, &streaming_limits).unwrap();
        })
        .expect("socket admission of packed closure");
    assert_eq!(admitted.staged_objects().count(), recipe.packs.len());
    assert_eq!(admitted.release().body_count(), count);
    drop(admitted);

    let mut bad_zstd = recipe.clone();
    bad_zstd.packs[0] = store.put(ObjectKind::Body, b"not a zstd frame").unwrap();
    let bad_root = store
        .put(ObjectKind::Recipe, &bad_zstd.encode())
        .unwrap()
        .hash;
    assert!(matches!(
        admit_local(
            COMPILER,
            &store,
            bad_root,
            &streaming_limits,
            &NativeSemantics
        ),
        Err(AdmissionError::Malformed(_))
    ));

    let mut extra_builder = PackedClosureBuilder::default();
    to_pack.sort_unstable_by_key(|row| row.0.hash);
    for ((body_ref, _, body, annex), pair) in to_pack.iter().zip(&recipe.bodies) {
        assert_eq!(pair.body, *body_ref);
        if pair.pack == Some(0) {
            extra_builder.add_body(body_ref.hash, body, annex).unwrap();
        }
    }
    let extra_hash = ContentHash([0xee; 32]);
    extra_builder
        .add_body(extra_hash, &to_pack[0].2, &to_pack[0].3)
        .unwrap();
    let extra_frame =
        crate::code_admission::packed::compress_pack(&extra_builder.encode()).unwrap();
    let mut extra_pack_recipe = recipe.clone();
    extra_pack_recipe.packs[0] = store.put(ObjectKind::Body, &extra_frame).unwrap();
    let extra_root = store
        .put(ObjectKind::Recipe, &extra_pack_recipe.encode())
        .unwrap()
        .hash;
    assert!(matches!(
        admit_local(COMPILER, &store, extra_root, &streaming_limits, &NativeSemantics),
        Err(AdmissionError::Extra(h)) if h == extra_hash
    ));

    let mut extra_inline = recipe.clone();
    let extra_group = Group {
        members: vec![Member {
            body: recipe.bodies[0].body.hash,
            slots: vec![Binding::External(ContentHash([0xaa; 32]))],
        }],
    };
    let inline = InlineGroup::from_group(Group::hash(&extra_group.encode()), &extra_group).unwrap();
    let extra_inline_hash = inline.hash;
    extra_inline.inline_groups.push(inline);
    extra_inline.inline_groups.sort_by_key(|g| g.hash);
    let extra_inline_root = store
        .put(ObjectKind::Recipe, &extra_inline.encode())
        .unwrap()
        .hash;
    assert!(matches!(
        admit_local(COMPILER, &store, extra_inline_root, &streaming_limits, &NativeSemantics),
        Err(AdmissionError::Extra(h)) if h == extra_inline_hash
    ));

    let mut bad_inline_hash = recipe.clone();
    bad_inline_hash.inline_groups[0].hash.0[0] ^= 1;
    bad_inline_hash.inline_groups.sort_by_key(|g| g.hash);
    let bad_inline_root = store
        .put(ObjectKind::Recipe, &bad_inline_hash.encode())
        .unwrap()
        .hash;
    assert!(matches!(
        admit_local(
            COMPILER,
            &store,
            bad_inline_root,
            &streaming_limits,
            &NativeSemantics
        ),
        Err(AdmissionError::Malformed(_))
    ));
}

#[derive(Clone, Copy, PartialEq)]
enum ChainKind {
    Loose,
    Packed,
    Resident,
    Retained,
    Edited,
}

struct StreamLaw {
    kind: ChainKind,
    module: hirsel_core_ir::Module,
    entry: FuncId,
}

impl StreamLaw {
    fn new(kind: ChainKind) -> Self {
        let (module, entry) = publication::law_module("", &["tests/body", "tests/streaming_chain"]);
        Self {
            kind,
            module,
            entry,
        }
    }

    fn measure(&self, values: &[u64]) {
        self.check(
            &values
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
        );
    }

    fn run(&self, generate: bool, input: &[u8]) -> Vec<u8> {
        let args = [self.kind as u64, generate.into(), 0, 0];
        let report =
            hirsel_core_eval::run_stdio(&self.module, self.entry, &args, 32 << 20, input, None);
        assert!(
            matches!(&report.outcome, hirsel_core_eval::Outcome::Returned(v) if v.as_slice() == [0]),
            "streaming_chain: {:?}, observations: {input:?}",
            report.outcome
        );
        report.stdout
    }

    fn check(&self, observations: &[u8]) {
        assert!(self.run(false, observations).is_empty());
    }
}

struct Chain {
    law: StreamLaw,
    fixture: Fixture,
    items: Vec<packed::PackItem>,
    one_body_bytes: usize,
    entry: Option<ContentHash>,
    leaf: Option<ContentHash>,
    constant: Option<ContentHash>,
}

// The canonical writer and live storage readers remain the systems under test.
// Assemble all three representations from the source produced by the same law.
fn chain(kind: ChainKind) -> Chain {
    use hirsel_core_ir::{
        StaticValue,
        address::{Group, Member},
        decode::{DecodeBudget, DecodeLimits},
        normal,
        release_recipe::InlineGroup,
        static_data,
    };
    let law = StreamLaw::new(kind);
    let sources = String::from_utf8(law.run(true, &[])).unwrap();
    let rows = sources.split_terminator('\0').collect::<Vec<_>>();
    assert_eq!(rows.len(), 40);
    let mut fixture = Fixture::new("entry");
    let mut items = Vec::new();
    let mut next = None;
    let mut leaf = None;
    let mut entry = None;
    let mut constant = None;
    let mut one_body_bytes = 0;
    for (i, source) in rows.into_iter().enumerate().rev() {
        let module = hirsel_core_ir::text::parse(source).unwrap();
        let positions = hirsel_core_ir::source::SourceMap::default();
        let (encoded, mut annex) =
            normal::encode_with_annex(&module, FuncId(0), &positions.positions());
        if i == 0 {
            annex.1 = Some(Vec::new());
            annex.2 = Some(vec![0, 0, 0, 0, 1, 6]);
            let mut decoded =
                normal::decode(&encoded.bytes, &DecodeBudget::fixture().debit()).unwrap();
            let export = &mut fixture.recipe.exports[0];
            export.identity = decoded
                .identity(FuncId(0), &DecodeBudget::fixture().debit())
                .unwrap();
            export.signature = decoded
                .signature(FuncId(0), &DecodeBudget::fixture().debit())
                .unwrap();
            fixture.recipe.launch.exit_status = false;
        }
        let annex = annex.encode();
        let body = fixture.object(ObjectKind::Body, encoded.bytes);
        let sites = fixture.object(ObjectKind::Annex, annex);
        let pair = BodyRef::loose(body, sites);
        fixture.recipe.bodies.push(pair);
        if i == 0 {
            entry = Some(body.hash);
        }
        let slots = if let Some(address) = next {
            vec![Binding::External(address)]
        } else if kind == ChainKind::Resident {
            leaf = Some(body.hash);
            let hirsel_core_ir::Static::Computed { ty, .. } = &module.statics[0] else {
                unreachable!("the leaf's first static is its constant")
            };
            let recipes = hirsel_core_layout::compute(&module.types).unwrap();
            let closure = static_data::value_closure(&module, ty).unwrap();
            let claim = static_data::value_hash(
                closure,
                ty,
                &StaticValue::Bits(5),
                &module.types,
                &recipes,
            );
            constant = Some(claim);
            vec![Binding::Value(claim)]
        } else {
            let probe = DecodeBudget::new(DecodeLimits {
                bytes: usize::MAX,
                members: usize::MAX,
                slots: usize::MAX,
                depth: usize::MAX,
                deadline: None,
            });
            let debit = probe.debit();
            let data = &fixture.objects[&ObjectKey {
                kind: ObjectKind::Body,
                hash: body.hash,
            }];
            let decoded = normal::decode(data, &debit).unwrap();
            let data = &fixture.objects[&ObjectKey {
                kind: ObjectKind::Annex,
                hash: sites.hash,
            }];
            Annex::decode(data, &decoded.module, &debit).unwrap();
            one_body_bytes = probe.peak_bytes();
            vec![]
        };
        next = Some(if kind == ChainKind::Loose {
            fixture.group(&[(pair, slots)], 0)
        } else {
            let group = Group {
                members: vec![Member {
                    body: body.hash,
                    slots,
                }],
            };
            let inline = InlineGroup::from_group(Group::hash(&group.encode()), &group).unwrap();
            let address = Group::member_address(inline.hash, 0);
            fixture.recipe.inline_groups.push(inline);
            let mut remove = |kind, hash| {
                fixture
                    .objects
                    .remove(&ObjectKey { kind, hash })
                    .unwrap()
                    .into()
            };
            items.push((
                body,
                sites,
                remove(ObjectKind::Body, body.hash),
                remove(ObjectKind::Annex, sites.hash),
            ));
            address
        });
    }
    fixture.recipe.exports[0].address = next.unwrap();
    fixture.recipe.inline_groups.sort_by_key(|g| g.hash);
    fixture.recipe.bodies.sort_by_key(|pair| pair.body.hash);
    if kind == ChainKind::Resident {
        items.sort_by_key(|item| item.0.hash);
    }
    Chain {
        law,
        fixture,
        items,
        one_body_bytes,
        entry,
        leaf,
        constant,
    }
}
