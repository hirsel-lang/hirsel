use super::*;
use hirsel_client::codec::encode;
use hirsel_code_admission::code_store::CodeStore;
use std::io::Read;
use std::process::Command;

fn sample_options() -> DedicatedOptions {
    DedicatedOptions::development(
        "x86_64-unknown-linux-gnu".into(),
        Backend::Direct,
        false,
        OutputKind::Executable,
        sample_toolchain(),
    )
}

fn sample_limits() -> Limits {
    Limits {
        recipe_bytes: 65_536,
        closure_objects: 8,
        object_bytes: 65_536,
        decoded_bytes: 1_048_576,
        members: 8,
        edges: 8,
        nesting: 8,
    }
}

fn sample_toolchain() -> ToolchainInputs {
    ToolchainInputs {
        compiler_identity: Hash32([0x11; 32]),
        runtime_digest: Hash32([0x22; 32]),
        linked_runtime_digest: Hash32([0x22; 32]),
        link_identity: Hash32([0x33; 32]),
        toolchain_image: Hash32([0x44; 32]),
        environment_digest: Hash32([0x55; 32]),
        engine_library_digest: Hash32([0x66; 32]),
        target_cpu: String::new(),
        llvm_features: String::new(),
    }
}

#[test]
fn hash32_encodes_as_32_raw_bytes_without_length_prefix() {
    let raw = encode(&Hash32([0xab; 32])).unwrap();
    assert_eq!(raw.len(), 32);
    assert!(raw.iter().all(|&b| b == 0xab));
    assert_eq!(decode::<Hash32>(&raw).unwrap(), Hash32([0xab; 32]));
}

#[test]
fn packed_and_dedicated_wire_types_roundtrip_and_match_tags() {
    let packed_req = PackedRequest {
        recipe: Hash32([0x0a; 32]),
        recipe_len: 600,
        decoded_bytes: 4096,
        toolchain: Hash32([0x0b; 32]),
        policy: 0,
        compiler: Hash32([0x0c; 32]),
        coreir: Hash32([0x0d; 32]),
        limits: sample_limits(),
        bodies: vec![vec![1, 2, 3]],
        roots: vec![Root {
            definition: "local%2Fapp@1/main/quad".into(),
            identity: Hash32([0x02; 32]),
            signature: Hash32([0x22; 32]),
            role: hirsel_mod::EntryRole::Callable as u32,
        }],
    };
    let bytes = encode(&packed_req).unwrap();
    assert_eq!(decode::<PackedRequest>(&bytes).unwrap(), packed_req);

    let unassembled = PackedReply::Unassembled(Hash32([0x0b; 32]), "PROG-9".into());
    let reply_bytes = encode(&unassembled).unwrap();
    assert_eq!(&reply_bytes[..4], &1u32.to_le_bytes());
    assert_eq!(decode::<PackedReply>(&reply_bytes).unwrap(), unassembled);

    let proved = PackedReply::Proved(Hash32([0x0b; 32]));
    let proved_bytes = encode(&proved).unwrap();
    assert_eq!(&proved_bytes[..4], &2u32.to_le_bytes());
    assert_eq!(decode::<PackedReply>(&proved_bytes).unwrap(), proved);

    assert_eq!(hirsel_mod::EntryRole::Callable as u32, 0);
    assert_eq!(hirsel_mod::EntryRole::Activation as u32, 1);
    assert_eq!(hirsel_mod::EntryRole::LocalCallable as u32, 2);
    assert_eq!(hirsel_mod::EntryRole::Program as u32, 3);
    assert_eq!(hirsel_mod::EntryRole::ServingFactory as u32, 4);
    assert_eq!(hirsel_mod::EntryRole::ClassInstall as u32, 5);
    assert_eq!(hirsel_mod::EntryRole::Prepare as u32, 6);

    let framed = encode_packed_request_with_frame(&packed_req, Some(b"HIRSCLOS\x01")).unwrap();
    let mut reader = Reader::new(&framed, false);
    assert_eq!(PackedRequest::read(&mut reader).unwrap(), packed_req);
    assert_eq!(Vec::<u8>::read(&mut reader).unwrap(), b"HIRSCLOS\x01");
    assert_eq!(reader.position(), framed.len());

    assert_eq!(encode(&Backend::Direct).unwrap(), 0u32.to_le_bytes());
    assert_eq!(encode(&Backend::Cranelift).unwrap(), 1u32.to_le_bytes());
    assert_eq!(encode(&Backend::Llvm).unwrap(), 2u32.to_le_bytes());

    let ded_req = DedicatedRequest {
        root: Hash32([0xaa; 32]),
        frame: b"HIRSCLOS\x01".to_vec(),
        limits: sample_limits(),
        options: sample_options(),
    };
    let ded_bytes = encode(&ded_req).unwrap();
    assert_eq!(decode::<DedicatedRequest>(&ded_bytes).unwrap(), ded_req);
}

#[test]
fn pack7_refusal_parser_extracts_row_symbol_and_class() {
    let parsed = parse_pack7_refusal(
        "PACK-7: serving pool refuses import row 42 (hirsel_core_ingress_right, class launch)",
    );
    assert_eq!(
        parsed,
        Some((
            42,
            "hirsel_core_ingress_right".to_owned(),
            "launch".to_owned(),
        ))
    );
    assert_eq!(parse_pack7_refusal("malformed: bad input"), None);
}

#[test]
fn closure_bundle_sorts_members_canonically() {
    let root = ContentHash([0x03; 32]);
    let body = ContentHash([0x01; 32]);
    let group = ContentHash([0x02; 32]);
    let frame = encode_closure_bundle(
        root,
        [
            (ObjectKind::Recipe, root, b"recipe".to_vec()),
            (ObjectKind::Group, group, b"group".to_vec()),
            (ObjectKind::Body, body, b"body".to_vec()),
        ],
    )
    .unwrap();
    assert_eq!(&frame[..8], b"HIRSCLOS");
    assert_eq!(frame[8], 1);
    let mut reader = hirsel_pkg::publication_closure::BundleReader::open(&frame[..], 4096).unwrap();
    assert_eq!(
        reader
            .key(|kind| kind == ObjectKind::Recipe.code())
            .unwrap(),
        bundle_key(ObjectKind::Recipe, root)
    );
    assert_eq!(reader.number().unwrap(), 3);
    let mut kinds = Vec::new();
    for _ in 0..3 {
        let (key, len, mut payload) = reader.entry(|_| true).unwrap();
        let mut buf = Vec::new();
        payload.read_to_end(&mut buf).unwrap();
        assert_eq!(buf.len(), len);
        kinds.push(key.kind);
    }
    reader.end().unwrap();
    assert_eq!(
        kinds,
        vec![
            ObjectKind::Body.code(),
            ObjectKind::Group.code(),
            ObjectKind::Recipe.code(),
        ]
    );
}

fn locate_dev_packed_place() -> Option<(PathBuf, ContentHash)> {
    let driver = std::env::var_os("HIRSEL_DEV_TEST_DRIVER")?;
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)?
        .join(driver)
        .canonicalize()
        .ok()?;
    let root = hirsel_config_schema::install_layout::installed_toolchain_root(&compiler)
        .ok()
        .flatten()
        .or_else(|| compiler.parent())?
        .join(hirsel_config_schema::install_layout::LIBEXEC);
    let bin = root.join("hirsel-packed-place");
    let pin = root.join("hirsel-packed-place.pin");
    if !bin.is_file() || !pin.is_file() {
        return None;
    }
    let mut digest = [0u8; 32];
    std::fs::File::open(&pin)
        .ok()?
        .read_exact(&mut digest)
        .ok()?;
    Some((bin, ContentHash(digest)))
}

#[test]
fn live_binary_roundtrips_assemble_packed_and_assemble_dedicated() {
    let Some((bin, pin)) = locate_dev_packed_place() else {
        return;
    };
    assert_eq!(
        hirsel_compiler::worker_digest(&bin).unwrap(),
        pin,
        "hirsel-packed-place digest must match its .pin"
    );

    // 1. `assemble-packed`: empty body list yields a decoded `PackedReply::Unassembled`
    //    echoing the caller's toolchain digest, via the pinned `hirsel_compiler::plans::packed_place` runner.
    let packed_req = PackedRequest {
        recipe: Hash32([0x0a; 32]),
        recipe_len: 64,
        decoded_bytes: 1024,
        toolchain: Hash32([0x0b; 32]),
        policy: 0,
        compiler: Hash32([0x0c; 32]),
        coreir: Hash32([0x0d; 32]),
        limits: sample_limits(),
        bodies: Vec::new(),
        roots: vec![Root {
            definition: "local%2Fapp@1/main/entry".into(),
            identity: Hash32([0x02; 32]),
            signature: Hash32([0x22; 32]),
            role: hirsel_mod::EntryRole::Callable as u32,
        }],
    };
    let packed_reply = assemble_packed_with_frame(&packed_req, None, false).unwrap();
    match packed_reply {
        PackedReply::Unassembled(toolchain, why) => {
            assert_eq!(toolchain, Hash32([0x0b; 32]));
            assert!(
                why.contains("local%2Fapp@1/main/entry"),
                "unexpected unassembled reason: {why}"
            );
        }
        other => panic!("expected Unassembled for missing body, got {other:?}"),
    }

    // 2. `assemble-dedicated`: invalid bundle magic yields a decoded `DedicatedReply::Unexecutable`.
    let ded_req = DedicatedRequest {
        root: Hash32([0xaa; 32]),
        frame: b"00000000".to_vec(),
        limits: sample_limits(),
        options: sample_options(),
    };
    let ded_reply = assemble_dedicated(&ded_req).unwrap();
    match ded_reply {
        DedicatedReply::Unexecutable(why) => {
            assert!(
                why.contains("unsupported") || why.contains("framing"),
                "unexpected unexecutable reason: {why}"
            );
        }
        other => panic!("expected Unexecutable for bad magic, got {other:?}"),
    }

    // 3. Unknown verb exits non-zero with a diagnostic from the pinned runner.
    let err = crate::packed_place("no-such-verb", Vec::new()).unwrap_err();
    assert!(err.contains("unknown verb"), "err: {err}");
}

#[test]
fn live_binary_assembles_minimal_coreir_packed_and_dedicated_end_to_end() {
    let Some((_bin, _pin)) = locate_dev_packed_place() else {
        return;
    };

    // Construct a minimal Core IR program `fn entry() -> () { return }` in a real CodeStore.
    let source = "\
core v1
sig g0 = () -> ()
inst n0 = app@1/main/entry [] []
fn f0 = n0 g0 {
b0:
  return
}";
    let module = hirsel_core_ir::text::parse(source).expect("valid minimal CoreIR");
    let sources = hirsel_core_ir::source::SourceMap::default();
    let (encoded, mut annex) = hirsel_core_ir::normal::encode_with_annex(
        &module,
        hirsel_core_ir::FuncId(0),
        &sources.positions(),
    );
    annex.1 = Some(Vec::new());
    let body_bytes = encoded.bytes;
    let annex_bytes = annex.encode();

    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path().join("code"));
    let body_ref = store.put(ObjectKind::Body, &body_bytes).unwrap();
    let annex_ref = store.put(ObjectKind::Annex, &annex_bytes).unwrap();

    let budget = limits::local_budget();
    let debit = budget.debit();
    let mut decoded = hirsel_core_ir::normal::decode(&body_bytes, &debit).unwrap();
    let identity = decoded.identity(hirsel_core_ir::FuncId(0), &debit).unwrap();
    let abi_sig = decoded
        .signature(hirsel_core_ir::FuncId(0), &debit)
        .unwrap();
    let signature = hirsel_core_ir::release_recipe::Export::signature(abi_sig, annex.3.as_ref());

    let group = hirsel_core_ir::address::Group {
        members: vec![hirsel_core_ir::address::Member {
            body: body_ref.hash,
            slots: Vec::new(),
        }],
    };
    let group_bytes = group.encode();
    let group_ref = store.put(ObjectKind::Group, &group_bytes).unwrap();
    let address = hirsel_core_ir::address::Group::member_address(group_ref.hash, 0);

    let recipe = Recipe {
        exports: vec![hirsel_core_ir::release_recipe::Export::serve(
            identity.clone(),
            address,
            signature,
            hirsel_core_ir::release_recipe::Serve::Program,
        )],
        groups: vec![group_ref],
        inline_groups: Vec::new(),
        packs: Vec::new(),
        bodies: vec![hirsel_core_ir::release_recipe::BodyRef::loose(
            body_ref, annex_ref,
        )],
        sources: Vec::new(),
        values: Vec::new(),
        foreign_modules: Vec::new(),
        foreign_archives: Vec::new(),
        root_reaches_native: false,
        opaque_spawns: Vec::new(),
        toolchain: Vec::new(),
        prepared: Vec::new(),
        launch: hirsel_core_ir::release_recipe::Launch {
            backend: hirsel_core_ir::release_recipe::Backend::Cranelift,
            target: "x86_64-unknown-linux-gnu".into(),
            root_limit: 1 << 20,
            n_place: 1,
            exit_status: false,
            unit: true,
            accepts_place_links: false,
            sizing: None,
            grants: Vec::new(),
        },
    };
    let recipe_bytes = recipe.encode();
    let root_ref = store.put(ObjectKind::Recipe, &recipe_bytes).unwrap();
    let admission_limits = limits::control_limits();

    let open = |kind, hash| store.open(kind, hash);
    let bodies = bodies_with(&open, &recipe, &admission_limits).unwrap();
    assert_eq!(bodies.len(), 1);
    let toolchain = ContentHash([0x5a; 32]);
    let compiler = ContentHash([0x6b; 32]);
    let packed_req = PackedRequest {
        recipe: root_ref.hash.into(),
        recipe_len: root_ref.len,
        decoded_bytes: 4096,
        toolchain: toolchain.into(),
        policy: 0,
        compiler: compiler.into(),
        coreir: root_ref.hash.into(),
        limits: Limits::from(&admission_limits),
        bodies,
        roots: vec![Root {
            definition: identity.definition.definition_identity(),
            identity: identity.digest().into(),
            signature: signature.into(),
            role: hirsel_mod::EntryRole::Callable as u32,
        }],
    };
    let reply = assemble_packed_with_frame(&packed_req, None, false).unwrap();
    let (record, hmod) = verify_packed_reply(
        root_ref.hash,
        root_ref.len,
        toolchain,
        "x86_64-unknown-linux-gnu",
        4096,
        reply,
    )
    .expect("minimal Core IR body should assemble into a verified .hmod");
    assert!(record.packed);
    assert_eq!(record.recipe, root_ref.hash);
    assert_eq!(hirsel_mod::digest(&hmod), record.digest);

    let offline_reply = assemble_packed_with_frame(&packed_req, None, true).unwrap();
    assert_eq!(offline_reply, PackedReply::Proved(toolchain.into()));

    let frame = closure_bundle_with(
        &open,
        root_ref.hash,
        &recipe_bytes,
        &recipe,
        &admission_limits,
    )
    .unwrap();
    let ded_req = DedicatedRequest {
        root: root_ref.hash.into(),
        frame,
        limits: Limits::from(&admission_limits),
        options: sample_options(),
    };
    let ded_reply = assemble_dedicated(&ded_req).unwrap();
    let DedicatedReply::Executable(executable) = ded_reply else {
        panic!("expected Executable reply, got {ded_reply:?}");
    };
    assert_eq!(
        dedicated_cache_key(&ded_req.options).unwrap(),
        (
            executable.key.toolchain_fingerprint.into(),
            executable.key.link_closure.into(),
        )
    );
    let link_obj_wire = encode(&DedicatedReply::LinkObject(executable.clone())).unwrap();
    assert_eq!(
        decode::<DedicatedReply>(&link_obj_wire).unwrap(),
        DedicatedReply::LinkObject(executable.clone())
    );
    assert_eq!(&executable.image[..4], b"\x7fELF");
    assert_eq!(executable.function_count, 1);
    let staging = tempfile::tempdir().unwrap();
    let (image_path, exec_record) =
        stage_assembled_executable(staging.path(), root_ref.len, 4096, &executable).unwrap();
    assert!(!exec_record.packed);
    assert_eq!(exec_record.recipe, root_ref.hash);
    assert_eq!(exec_record.digest, executable.image_digest.into());
    match hirsel_pack::TARGET {
        hirsel_core_layout::Target::X86_64Linux => {
            let status = Command::new(&image_path).status().unwrap();
            assert!(status.success(), "assembled ELF exited with {status}");
        }
        hirsel_core_layout::Target::Aarch64Linux
        | hirsel_core_layout::Target::Aarch64Darwin
        | hirsel_core_layout::Target::Aarch64Ios
        | hirsel_core_layout::Target::Aarch64IosSim => {}
    }
}
