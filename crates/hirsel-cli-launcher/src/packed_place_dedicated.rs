//! Dedicated executable assembly helpers over `hirsel-packed-place assemble-dedicated`.
use super::*;

hirsel_client::wire! {
    struct DedicatedOptions {
        target: String,
        backend: Backend,
        codegen: CodegenProfile,
        output_kind: OutputKind,
        recording: bool,
        profiling: bool,
        debug_lines: bool,
        place_allowance: Option<u64>,
        stack_reserve: Option<u64>,
        instance_limit: Option<u64>,
        exec_grant_bases: Vec<Vec<u8>>,
        replay: Option<Vec<u8>>,
        logical_charge_report: Option<Vec<u8>>,
        source_pin: Option<Hash32>,
        guest_pin: Option<Hash32>,
        has_foreign_grants: bool,
        llvm_facts_disabled: bool,
        llvm_printed_oracle: bool,
        coverage_scope: Option<Vec<u8>>,
        test_admission: bool,
        store_teardown: bool,
        capture: bool,
        sim_world: bool,
        entry_mode: EntryMode,
        toolchain: ToolchainInputs,
        std_side: Option<StdSideKeys>,
    }
}

impl DedicatedOptions {
    /// Mirrors `assemble_dedicated_key.development_options` and launcher `NativeOptions::development`.
    pub fn development(
        target: String,
        backend: Backend,
        recording: bool,
        output_kind: OutputKind,
        toolchain: ToolchainInputs,
    ) -> Self {
        let codegen = CodegenProfile::native_default(&backend);
        Self {
            target,
            backend,
            codegen,
            output_kind,
            recording,
            profiling: false,
            debug_lines: false,
            place_allowance: None,
            stack_reserve: None,
            instance_limit: None,
            exec_grant_bases: Vec::new(),
            replay: None,
            logical_charge_report: None,
            source_pin: None,
            guest_pin: None,
            has_foreign_grants: false,
            llvm_facts_disabled: false,
            llvm_printed_oracle: false,
            coverage_scope: None,
            test_admission: false,
            store_teardown: false,
            capture: false,
            sim_world: false,
            entry_mode: EntryMode::Serve,
            toolchain,
            std_side: None,
        }
    }
}

hirsel_client::wire! {
    struct DedicatedKey {
        recipe_root: Hash32,
        emitter: Hash32,
        image: Hash32,
        codegen: Hash32,
        toolchain_fingerprint: Hash32,
        link_closure: Hash32,
        recording: bool,
        packed_install: bool,
        digest: Hash32,
    }
}

hirsel_client::wire! {
    struct AssembledExecutable {
        key: DedicatedKey,
        entry_function: u32,
        function_count: u64,
        code_bytes: u64,
        image: Vec<u8>,
        image_digest: Hash32,
    }
}

hirsel_client::wire! {
    struct DedicatedRequest {
        root: Hash32,
        frame: Vec<u8>,
        limits: Limits,
        options: DedicatedOptions,
    }
}

hirsel_client::wire! {
    enum DedicatedReply {
        0 => Executable(executable: AssembledExecutable),
        1 => Unexecutable(why: String),
        2 => LinkObject(executable: AssembledExecutable),
    }
}

/// Stream `assemble-dedicated` directly from an admitted release and its lease
/// without buffering the `HIRSCLOS` closure bundle or encoded request in RAM.
pub(crate) fn assemble_dedicated_from_admitted(
    release: &RuntimeRelease,
    lease: &ReleaseLease<'_>,
    limits: &AdmissionLimits,
    options: DedicatedOptions,
) -> Result<DedicatedReply, String> {
    let reservation = lease.reservation();
    let root = release.root();
    let recipe_bytes = release.recipe_bytes();
    let recipe = release.recipe();
    let wire_limits = Limits::from(limits);
    let mut tail = Writer::new(false);
    wire_limits
        .write(&mut tail)
        .and_then(|()| options.write(&mut tail))
        .map_err(|e| format!("encode assemble-dedicated options: {e}"))?;
    let tail = tail.finish();
    let output = crate::packed_place_stream("assemble-dedicated", &[], move |out| {
        out.write_all(&root.0)?;
        let open = |kind: ObjectKind, hash: ContentHash| reservation.open(ObjectKey { kind, hash });
        stream_closure_bundle_with(&open, root, recipe_bytes, recipe, limits, out)?;
        out.write_all(&tail)
    })?;
    decode(&output).map_err(|e| format!("decode assemble-dedicated reply: {e}"))
}

/// Deterministic `(toolchain_fingerprint, link_closure)` cache key for `options`,
/// matching `compiler/hirsel-packed-place/assemble_dedicated_key.hirsel`.
pub(crate) fn dedicated_cache_key(options: &DedicatedOptions) -> (ContentHash, ContentHash) {
    fn put_bool(out: &mut Vec<u8>, v: bool) {
        out.push(u8::from(v));
    }
    fn put_u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn put_u64(out: &mut Vec<u8>, v: u64) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
        put_u64(out, bytes.len() as u64);
        out.extend_from_slice(bytes);
    }
    fn put_opt_hash(out: &mut Vec<u8>, hash: Option<Hash32>) {
        match hash {
            Some(h) => {
                out.push(1);
                out.extend_from_slice(&h.0);
            }
            None => out.push(0),
        }
    }
    fn put_opt_u64(out: &mut Vec<u8>, value: Option<u64>) {
        match value {
            Some(n) => {
                out.push(1);
                put_u64(out, n);
            }
            None => out.push(0),
        }
    }
    fn put_opt_bytes(out: &mut Vec<u8>, value: Option<&[u8]>) {
        match value {
            Some(bytes) => {
                out.push(1);
                put_bytes(out, bytes);
            }
            None => out.push(0),
        }
    }

    let backend_tag = match options.backend {
        Backend::Cranelift => 0u32,
        Backend::Llvm => 1u32,
        Backend::Direct => 2u32,
    };
    let codegen_tag = match options.codegen {
        CodegenProfile::Debug => 0u32,
        CodegenProfile::Size => 1u32,
        CodegenProfile::Release => 2u32,
    };
    let output_kind_tag = match options.output_kind {
        OutputKind::Executable => 0u32,
        OutputKind::Module => 1u32,
        OutputKind::StaticLibrary => 2u32,
    };
    let optimised = options.backend == Backend::Llvm && options.codegen == CodegenProfile::Release;

    let mut emission = Vec::new();
    put_u32(&mut emission, 1);
    emission.extend_from_slice(&options.toolchain.compiler_identity.0);
    emission.extend_from_slice(&options.toolchain.runtime_digest.0);
    emission.extend_from_slice(&options.toolchain.engine_library_digest.0);
    put_bytes(&mut emission, options.target.as_bytes());
    put_u32(&mut emission, backend_tag);
    put_bytes(&mut emission, b"hirsel.native-codegen.v1");
    put_u32(&mut emission, codegen_tag);
    put_bool(&mut emission, options.recording);
    put_bool(&mut emission, options.profiling);
    put_bool(&mut emission, options.logical_charge_report.is_some());
    put_bool(&mut emission, options.has_foreign_grants);
    put_bool(
        &mut emission,
        options.backend == Backend::Llvm && options.llvm_facts_disabled,
    );
    if let Some(scope) = &options.coverage_scope {
        put_bytes(&mut emission, b"hirsel.coverage.v1");
        put_bytes(&mut emission, scope);
    }
    if options.test_admission {
        put_bytes(&mut emission, b"hirsel.test-admission.v1");
    }
    if options.store_teardown {
        put_bytes(&mut emission, b"hirsel.store-teardown.v1");
    }
    if options.capture {
        put_bytes(&mut emission, b"hirsel.capture.v1");
    }
    if options.sim_world {
        put_bytes(&mut emission, b"hirsel.sim-world.v1");
    }
    match options.output_kind {
        OutputKind::Module => put_bytes(&mut emission, b"hirsel.pack-module.v1"),
        OutputKind::StaticLibrary => put_bytes(&mut emission, b"hirsel.pack-host.v1"),
        OutputKind::Executable => {}
    }

    let mut emitter_buf = Vec::new();
    put_bytes(&mut emitter_buf, &emission);
    put_bytes(&mut emitter_buf, options.toolchain.target_cpu.as_bytes());
    put_bytes(&mut emitter_buf, options.toolchain.llvm_features.as_bytes());
    put_bool(&mut emitter_buf, optimised && options.llvm_printed_oracle);
    let emitter = ContentHash::of_parts("hirsel.recipe-emitter.v2", [&emitter_buf[..]]);

    let mut image = ContentHash(options.toolchain.toolchain_image.0);
    if let Some(pin) = options.source_pin {
        let mut payload = [0u8; 64];
        payload[..32].copy_from_slice(&image.0);
        payload[32..].copy_from_slice(&pin.0);
        image = ContentHash::of_parts("hirsel.dedicated-source-worker.v1", [&payload[..]]);
    }
    if let Some(pin) = options.guest_pin {
        let mut payload = [0u8; 64];
        payload[..32].copy_from_slice(&image.0);
        payload[32..].copy_from_slice(&pin.0);
        image = ContentHash::of_parts("hirsel.dedicated-guest-worker.v1", [&payload[..]]);
    }

    let mut codegen_buf = Vec::new();
    let (std_key, lent_key) = match &options.std_side {
        Some(side) => (Some(side.key), side.lent_key),
        None => (None, None),
    };
    put_opt_hash(&mut codegen_buf, std_key);
    put_opt_hash(&mut codegen_buf, lent_key);
    codegen_buf.extend_from_slice(&emitter.0);
    put_opt_u64(
        &mut codegen_buf,
        if optimised {
            options.instance_limit
        } else {
            None
        },
    );
    codegen_buf.extend_from_slice(&options.toolchain.environment_digest.0);
    put_u32(&mut codegen_buf, output_kind_tag);
    let codegen = ContentHash::of_parts("hirsel.release-codegen.v2", [&codegen_buf[..]]);

    let mut fp_buf = Vec::new();
    fp_buf.extend_from_slice(&codegen.0);
    fp_buf.extend_from_slice(&image.0);
    fp_buf.extend_from_slice(&options.toolchain.runtime_digest.0);
    fp_buf.extend_from_slice(&options.toolchain.linked_runtime_digest.0);
    fp_buf.extend_from_slice(&options.toolchain.link_identity.0);
    put_bool(&mut fp_buf, options.debug_lines);
    put_bool(&mut fp_buf, options.recording);
    put_opt_u64(&mut fp_buf, options.place_allowance);
    put_opt_u64(&mut fp_buf, options.stack_reserve);
    put_u64(&mut fp_buf, options.exec_grant_bases.len() as u64);
    for base in &options.exec_grant_bases {
        put_bytes(&mut fp_buf, base);
    }
    put_opt_bytes(&mut fp_buf, options.replay.as_deref());
    put_opt_bytes(&mut fp_buf, options.logical_charge_report.as_deref());
    let fingerprint = ContentHash::of_parts("hirsel.assembly-environment.v5", [&fp_buf[..]]);

    let link_closure = ContentHash::of_parts(
        "hirsel.foreign-link-closure.v1",
        [
            options.toolchain.link_identity.0.as_slice(),
            options.toolchain.linked_runtime_digest.0.as_slice(),
        ],
    );
    (fingerprint, link_closure)
}

/// Verify an `AssembledExecutable` returned by `hirsel-packed-place assemble-dedicated`, write
/// the executable into `staging_dir/image` with mode `0o755`, and build its `AssemblyRecord`.
pub fn stage_assembled_executable(
    staging_dir: &Path,
    recipe_len: u64,
    decoded_bytes: u64,
    executable: &AssembledExecutable,
) -> io::Result<(PathBuf, AssemblyRecord)> {
    let mut hasher = Sha256Writer::default();
    hasher.write_all(&executable.image)?;
    let actual_digest = ContentHash(hasher.finish());
    if actual_digest != ContentHash::from(executable.image_digest) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "assembled executable digest mismatch",
        ));
    }
    let path = staging_dir.join("image");
    std::fs::write(&path, &executable.image)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    let record = AssemblyRecord::with_digest(
        ObjectRef {
            hash: executable.key.recipe_root.into(),
            len: recipe_len,
        },
        executable.key.toolchain_fingerprint.into(),
        executable.key.link_closure.into(),
        decoded_bytes,
        actual_digest,
        executable.key.recording,
    );
    Ok((path, record))
}

/// Verify a relocatable `AssembledExecutable` (`DedicatedReply::LinkObject`), link it with the
/// pinned link recipe and runtime archive into `staging_dir/image`, and build its `AssemblyRecord`
/// using the final linked executable's digest.
pub(crate) fn link_assembled_object(
    staging_dir: &Path,
    recipe_len: u64,
    decoded_bytes: u64,
    executable: &AssembledExecutable,
    link_recipe: &hirsel_core_driver::native::LinkRecipe,
    runtime: &Path,
) -> Result<(PathBuf, AssemblyRecord), NativeStop> {
    let mut hasher = Sha256Writer::default();
    hasher.write_all(&executable.image)?;
    let object_digest = ContentHash(hasher.finish());
    if object_digest != ContentHash::from(executable.image_digest) {
        return Err(NativeStop::Entry(
            "assembled dedicated link object digest mismatch".into(),
        ));
    }
    let object_path = staging_dir.join("dedicated.o");
    std::fs::write(&object_path, &executable.image)?;
    let exe_path = staging_dir.join("image");
    hirsel_core_driver::native::direct_link(
        link_recipe,
        &[object_path, runtime.to_path_buf()],
        None,
        &exe_path,
        false,
        false,
        false,
    )?;
    let mut exe_file = std::fs::File::open(&exe_path)?;
    let mut exe_hasher = Sha256Writer::default();
    io::copy(&mut exe_file, &mut exe_hasher)?;
    let actual_digest = ContentHash(exe_hasher.finish());
    let record = AssemblyRecord::with_digest(
        ObjectRef {
            hash: executable.key.recipe_root.into(),
            len: recipe_len,
        },
        executable.key.toolchain_fingerprint.into(),
        executable.key.link_closure.into(),
        decoded_bytes,
        actual_digest,
        executable.key.recording,
    );
    Ok((exe_path, record))
}
