//! The C main owns argv views, calls the named OS boundary, then frees views.
use super::*;
use cranelift_codegen::ir::{InstBuilder, Value, condcodes::IntCC};
use hirsel_core_layout::abi_layout as abi;

pub(super) fn emit(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    target: Target,
    plan: &Plan<'_>,
    data: &data::Tables,
    entries: &[FuncId],
    foreign_waits: bool,
    uses: RuntimeUses,
    build: Option<DataId>,
    descriptors: Option<(DataId, DataId)>,
    launch: DataId,
) -> Result<()> {
    let mut context = object.make_context();
    context.func.signature = signature(object, &[I32, I64], Some(I32));
    let main = object
        .declare_function("main", Linkage::Export, &context.func.signature)
        .map_err(error)?;
    let mut frontend = FunctionBuilderContext::new();
    let mut f = Code {
        object,
        b: FunctionBuilder::new(&mut context.func, &mut frontend),
    };
    let start = f.b.create_block();
    f.b.append_block_params_for_function_params(start);
    f.b.switch_to_block(start);
    let parameters = f.b.block_params(start).to_vec();
    if plan.front_reload_stdin {
        let status = f.value_call("hirsel_core_front_reload_stdin", I8, &parameters)?;
        let (failed, ready) = f.if_nonzero(status);
        f.b.switch_to_block(failed);
        let status = f.b.ins().uextend(I32, status);
        f.b.ins().return_(&[status]);
        f.b.switch_to_block(ready);
    }
    match target.arch() {
        hirsel_core_layout::Arch::X86_64 => f.void_call("hirsel_core_init_isa", &[])?,
        hirsel_core_layout::Arch::Aarch64 => {}
    }
    if plan.law_timing {
        f.void_call("hirsel_core_law_timing_init", &[])?;
    }
    if let Some((keys, symbols)) = &plan.reach {
        for (index, symbol) in symbols.iter().enumerate() {
            let word = (index as u64).to_le_bytes().to_vec();
            data::bytes(f.object, Some(symbol), word, 8)?;
        }
        let text: Vec<u8> = keys
            .iter()
            .flat_map(|key| key.bytes().chain([b'\n']))
            .collect();
        let len = f.constant(text.len() as u64);
        let count = f.constant(keys.len() as u64);
        let text = data::bytes(f.object, None, text, 1)?;
        let text = f.address(text);
        f.void_call("hirsel_core_law_reach_sites", &[text, len, count])?;
    }
    if let Some(bytes) = plan.stack_reserve() {
        let bytes = f.constant(bytes);
        f.void_call("hirsel_core_stack_reserve", &[bytes])?;
    }
    if plan.coverage {
        coverage_open(&mut f, target.object_format(), main)?;
    }
    if let Some(symbol) = &plan.store_teardown_fn {
        let sig = signature(f.object, &[I64, I64, I64], Some(I8));
        let func = f
            .object
            .declare_function(symbol, Linkage::Import, &sig)
            .map_err(error)?;
        let func = f.object.declare_func_in_func(func, f.b.func);
        let addr = f.b.ins().func_addr(I64, func);
        f.void_call("hirsel_core_test_db_teardown_register", &[addr])?;
    }
    if entries.len() > 1 && !plan.exec.is_empty() {
        match target.os() {
            hirsel_core_layout::Os::Macos => {
                f.void_call("hirsel_core_os_exec_helper", &parameters)?;
            }
            hirsel_core_layout::Os::Linux | hirsel_core_layout::Os::Ios => {}
        }
    }
    let entry = select_entry(&mut f, entries, plan, parameters[0], parameters[1])?;
    let (n, process_argv) = if entries.len() == 1 {
        let argc = f.b.ins().uextend(I64, parameters[0]);
        (f.b.ins().iadd_imm_s(argc, -1), parameters[1])
    } else {
        // Skip the selector. The runtime consumes the validated Exec approvals.
        (
            f.constant(plan.exec.len() as u64),
            f.b.ins().iadd_imm_u(parameters[1], 8),
        )
    };
    let one = f.constant(1);
    let size = f.constant(16);
    let count = f.b.ins().select(n, n, one);
    let args = f.value_call("calloc", I64, &[count, size])?;
    let (allocated, stopped) = f.if_nonzero(args);
    f.b.switch_to_block(stopped);
    let message = f.string(b"run stop: HostMemory\n")?;
    let stderr = f
        .object
        .declare_data(
            // libSystem names its stderr stream `__stderrp`.
            match target.os() {
                hirsel_core_layout::Os::Linux => "stderr",
                hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => "__stderrp",
            },
            Linkage::Import,
            true,
            false,
        )
        .map_err(error)?;
    let stderr_address = f.address(stderr);
    let stderr = f.load(I64, stderr_address, 0);
    f.value_call("fputs", I32, &[message, stderr])?;
    f.return_i32(102);
    f.b.switch_to_block(allocated);
    argv(&mut f, process_argv, args, n)?;
    let config = f.stack(abi::OS_CONFIG_BYTES, 3);
    let directories = f.address(data.directories);
    let requirements = f.address(data.parameters);
    let limit = f.constant(plan.root_limit);
    let mut grant_mask = hirsel_core_net::derived_grant_mask(plan.parameters);
    let has_host_net = plan.parameters.iter().enumerate().any(|(i, p)| {
        p.kind() == hirsel_core_ids::launch::GrantKind::Net && !plan.slot_is_sim_net(i, p.kind())
    });
    if !has_host_net {
        grant_mask &= !hirsel_core_ids::launch::GrantKind::Net.bit();
    }
    let mask = f.constant(grant_mask);
    let directories_count = hirsel_core_net::bound_directories(plan.parameters).count();
    let directories_len = f.constant(directories_count as u64);
    let secret_grants_count = hirsel_core_net::bound_secret_grants(plan.parameters).count();
    let cred_grants_count = hirsel_core_net::bound_cred_grants(plan.parameters).count();
    let has_cred_grant = hirsel_core_net::bound_cred_grants(plan.parameters).any(|g| g.is_some());
    let parameters_len = f.constant(plan.parameters.len() as u64);
    let streams = f.constant((2u64 << 32) | 1);
    let net_rules = f.address(data.net_rules);
    let net_rules_len = f.constant((plan.net_rules.len() + plan.unix_roots.len()) as u64);
    let triple = target.triple();
    let target_data = data::bytes(f.object, None, triple.as_bytes().to_vec(), 1)?;
    let target_address = f.address(target_data);
    let target_len = f.constant(triple.len() as u64);
    let mut has_startup_table = false;
    let mut table = |needed: bool, symbol: &str| -> Result<Value> {
        if !needed {
            return Ok(f.constant(0));
        }
        has_startup_table = true;
        let operations = f
            .object
            .declare_data(symbol, Linkage::Import, false, false)
            .map_err(error)?;
        Ok(f.address(operations))
    };
    use hirsel_core_ids::launch::GrantKind;
    // A managed Place or recording can receive the launcher's scratch directory.
    let directory_ops = table(
        directories_count > 0 || plan.place || plan.recording,
        "hirsel_core_os_directory_ops",
    )?;
    let process_ops = table(
        plan.replay.is_none() && grant_mask & GrantKind::Process.bit() != 0,
        "hirsel_core_os_process_ops",
    )?;
    // A seat's Net and resolver arrive on private launcher descriptors.
    let socket_activation = table(
        plan.replay.is_none() && (grant_mask & GrantKind::Net.bit() != 0 || uses.reads_seat),
        if uses.reads_seat && plan.identity == "platform@1/platform_main/store_control" {
            "hirsel_core_os_store_control_activation"
        } else {
            "hirsel_core_os_socket_activation"
        },
    )?;
    let secret_ops = table(
        plan.replay.is_none() && secret_grants_count > 0,
        "hirsel_core_os_secret_ops",
    )?;
    let cred_ops = table(has_cred_grant, "hirsel_core_os_cred_ops")?;
    let env_ops = table(
        plan.replay.is_none() && grant_mask & GrantKind::Env.bit() != 0,
        "hirsel_core_os_env_ops",
    )?;
    let exec_ops = table(!plan.exec.is_empty(), "hirsel_core_os_exec_ops")?;
    let stdin_secret_ops = table(
        plan.replay.is_none() && uses.reads_secret && grant_mask & GrantKind::Stdin.bit() != 0,
        "hirsel_core_os_stdin_secret_ops",
    )?;
    let places_ops = table(plan.uses_places_stream(), "hirsel_core_os_places_ops")?;
    let place_ops = table(plan.place, "hirsel_core_os_place_ops")?;
    let compiler_ops = if plan.designates_compiler() {
        has_startup_table = true;
        // CompilerOperations lives in this entry, including for a shared slab host.
        let methods = f
            .object
            .declare_data(
                "hirsel_core_os_compiler_table",
                Linkage::Import,
                false,
                false,
            )
            .map_err(error)?;
        let mut grant = vec![0; 8];
        for pin in [plan.source_pin, plan.guest_pin] {
            grant.extend_from_slice(&pin.map_or([0; 32], |hash| hash.0));
        }
        let grant = data::define(f.object, None, grant, 8, &[(0, methods)])?;
        f.address(grant)
    } else {
        f.constant(0)
    };
    let revision = f
        .object
        .declare_data("hirsel_code_revision", Linkage::Import, false, false)
        .map_err(error)?;
    let revision = f.address(revision);
    let launch_word = f.address(launch);
    let place = f.load(I64, launch_word, 0);
    let loaders = match data.loaders {
        Some(table) => f.address(table),
        None => f.constant(0),
    };
    let foreign_pins = match data.foreign_pins {
        Some(table) => f.address(table),
        None => f.constant(0),
    };
    let foreign_pins_len = f.constant(plan.foreign_pins.len() as u64);
    let cores = super::launch_config::cores(plan.parameters);
    for (offset, value) in [
        (
            abi::OS_CONFIG_CORES,
            f.constant(cores.map_or(0, |count| u64::from(count) + 1)),
        ),
        (abi::OS_CONFIG_LOADERS, loaders),
        (abi::OS_CONFIG_FOREIGN_PINS, foreign_pins),
        (abi::OS_CONFIG_FOREIGN_PINS_LEN, foreign_pins_len),
        (abi::OS_CONFIG_ROOT_LIMIT, limit),
        (abi::OS_CONFIG_ARGS, args),
        (abi::OS_CONFIG_ARGS_LEN, n),
        (abi::OS_CONFIG_DIRECTORIES, directories),
        (abi::OS_CONFIG_DIRECTORIES_LEN, directories_len),
        (abi::OS_CONFIG_GRANT_MASK, mask),
        (abi::OS_CONFIG_STREAMS, streams),
        (abi::OS_CONFIG_PARAMETERS, requirements),
        (abi::OS_CONFIG_PARAMETERS_LEN, parameters_len),
        (abi::OS_CONFIG_NET_RULES, net_rules),
        (abi::OS_CONFIG_NET_RULES_LEN, net_rules_len),
        (abi::OS_CONFIG_TARGET, target_address),
        (abi::OS_CONFIG_TARGET_LEN, target_len),
        (abi::OS_CONFIG_DIRECTORY_OPS, directory_ops),
        (abi::OS_CONFIG_PROCESS_OPS, process_ops),
        (abi::OS_CONFIG_SOCKET_ACTIVATION, socket_activation),
        (abi::OS_CONFIG_SECRET_GRANTS, f.address(data.secret_grants)),
        (
            abi::OS_CONFIG_SECRET_GRANTS_LEN,
            f.constant(secret_grants_count as u64),
        ),
        (abi::OS_CONFIG_SECRET_OPS, secret_ops),
        (abi::OS_CONFIG_CRED_OPS, cred_ops),
        (abi::OS_CONFIG_PLACES_OPS, places_ops),
        (abi::OS_CONFIG_PLACE_OPS, place_ops),
        (abi::OS_CONFIG_CRED_GRANTS, f.address(data.cred_grants)),
        (
            abi::OS_CONFIG_CRED_GRANTS_LEN,
            f.constant(cred_grants_count as u64),
        ),
        (abi::OS_CONFIG_ENV_PATTERNS, f.address(data.env_patterns)),
        (
            abi::OS_CONFIG_ENV_PATTERNS_LEN,
            f.constant(plan.env_patterns.as_ref().map_or(0, String::len) as u64),
        ),
        (abi::OS_CONFIG_ENV_OPS, env_ops),
        (abi::OS_CONFIG_EXEC_BINDINGS, f.address(data.exec_bindings)),
        (
            abi::OS_CONFIG_EXEC_BINDINGS_LEN,
            f.constant(plan.exec.len() as u64),
        ),
        (abi::OS_CONFIG_EXEC_OPS, exec_ops),
        (abi::OS_CONFIG_REVISION, revision),
        (abi::OS_CONFIG_PLACE, place),
        (abi::OS_CONFIG_COMPILER_OPS, compiler_ops),
        (abi::OS_CONFIG_STDIN_SECRET_OPS, stdin_secret_ops),
        (
            abi::OS_CONFIG_WORKERS,
            f.constant(u64::from(plan.workers.unwrap_or(0))),
        ),
    ] {
        f.store(value, config, offset);
    }
    let names = f.address(data.names);
    let sources = f.address(data.sources);
    let build = build.map(|build| f.address(build));
    let status = if let (Some(replay), Some(build)) = (plan.replay, build) {
        let path = f.string(replay.path.as_bytes())?;
        let identity = f.string(plan.identity.as_bytes())?;
        let mode = f.constant(if replay.diagnose { 2 } else { 1 });
        let (descriptors, spawns) = match descriptors {
            Some((descriptors, spawns)) => (f.address(descriptors), f.address(spawns)),
            None => (f.constant(0), f.constant(0)),
        };
        // A capture build replays under the capture runtime, which takes
        // the replay entry's arguments and is in the capture archive alone.
        let replay = if plan.capture {
            hirsel_core_ir::capture::ANCHORS
        } else {
            "hirsel_core_os_replay"
        };
        f.value_call(
            replay,
            I8,
            &[
                config,
                names,
                sources,
                entry,
                path,
                mode,
                identity,
                revision,
                build,
                descriptors,
                spawns,
            ],
        )?
    } else if let Some(build) = build {
        let identity = f.string(plan.identity.as_bytes())?;
        match descriptors {
            Some((descriptors, spawns)) => {
                let descriptors = f.address(descriptors);
                let spawns = f.address(spawns);
                let waits = f.b.ins().iconst(I8, i64::from(foreign_waits));
                f.value_call(
                    "hirsel_core_os_run_recording_with_units",
                    I8,
                    &[
                        config,
                        names,
                        sources,
                        entry,
                        identity,
                        revision,
                        build,
                        descriptors,
                        spawns,
                        waits,
                    ],
                )?
            }
            None => f.value_call(
                "hirsel_core_os_run_recording",
                I8,
                &[config, names, sources, entry, identity, revision, build],
            )?,
        }
    } else if plan.sim_world() {
        let omit_digest = f.b.ins().iconst(I8, i64::from(plan.omit_digest(uses)));
        let waits = f.b.ins().iconst(I8, i64::from(foreign_waits));
        let has_foreign = f.b.ins().iconst(I8, i64::from(!plan.foreign.is_empty()));
        f.value_call(
            "hirsel_core_os_run_sim_world",
            I8,
            &[
                config,
                names,
                sources,
                entry,
                omit_digest,
                waits,
                has_foreign,
            ],
        )?
    } else if !plan.foreign.is_empty() {
        let waits = f.b.ins().iconst(I8, i64::from(foreign_waits));
        let runner = if uses.spawns_units || cores.unwrap_or(0) > 0 {
            "hirsel_core_os_run_foreign_with_units"
        } else {
            "hirsel_core_os_run_foreign_with_sources"
        };
        f.value_call(runner, I8, &[config, names, sources, entry, waits])?
    } else if uses.spawns_units || cores.unwrap_or(0) > 0 {
        let omit_digest = f.b.ins().iconst(I8, i64::from(plan.omit_digest(uses)));
        f.value_call(
            "hirsel_core_os_run_with_units",
            I8,
            &[config, names, sources, entry, omit_digest],
        )?
    } else {
        let omit_digest = plan.omit_digest(uses);
        let runner = if omit_digest
            && !has_startup_table
            && data.loaders.is_none()
            && plan.output_streams_only()
        {
            "hirsel_core_os_run_output_streams"
        } else if omit_digest {
            "hirsel_core_os_run_without_digest"
        } else {
            "hirsel_core_os_run_with_sources"
        };
        f.value_call(runner, I8, &[config, names, sources, entry])?
    };
    f.void_call("free", &[args])?;
    if let Some(path) = &plan.charge_report {
        report::emit(&mut f, path)?;
    }
    let status = f.b.ins().uextend(I32, status);
    if plan.coverage {
        // The test's result decides the exit status here, so the outcome is
        // written here: a run that never returns leaves it "not recorded".
        f.void_call("hirsel_core_coverage_outcome", &[status])?;
    }
    f.b.ins().return_(&[status]);
    f.b.seal_all_blocks();
    f.b.finalize(f.object.target_config());
    unwind.define(object, main, &mut context).map_err(error)
}

/// Map the flag section onto the raw file before user code and before any
/// thread starts. The entry's own eight zero bytes are a record-free padding
/// word, so the section and its linker-defined bounds exist in every coverage
/// executable, also one whose bodies have no sites.
fn coverage_open(
    f: &mut Code<'_, '_>,
    format: hirsel_core_layout::ObjectFormat,
    main: FuncId,
) -> Result<()> {
    let mut padding = DataDescription::new();
    padding.define(vec![0; 8].into_boxed_slice());
    hirsel_cranelift::core::place_coverage_record(&mut padding, format);
    let id = f
        .object
        .declare_anonymous_data(true, false)
        .map_err(error)?;
    f.object.define_data(id, &padding).map_err(error)?;
    let mut bound = |name: &str| -> Result<Value> {
        let id = f
            .object
            .declare_data(name, Linkage::Import, true, false)
            .map_err(error)?;
        Ok(f.address(id))
    };
    let [start, stop] = hirsel_core_ir::coverage::bounds(format);
    let start = bound(start)?;
    let stop = bound(stop)?;
    let length = f.b.ins().isub(stop, start);
    let main = f.object.declare_func_in_func(main, f.b.func);
    let entry = f.b.ins().func_addr(I64, main);
    f.void_call("hirsel_core_coverage_open", &[start, length, entry])
}

fn select_entry(
    f: &mut Code<'_, '_>,
    entries: &[FuncId],
    plan: &Plan<'_>,
    argc: Value,
    argv: Value,
) -> Result<Value> {
    let address = |f: &mut Code<'_, '_>, entry| {
        let function = f.object.declare_func_in_func(entry, f.b.func);
        f.b.ins().func_addr(I64, function)
    };
    if let [entry] = entries {
        return Ok(address(f, *entry));
    }
    let expected_argc = 2 + plan.exec.len() as i64;
    let valid = f.b.ins().icmp_imm(IntCC::Equal, argc, expected_argc);
    let (read, refuse) = f.if_nonzero(valid);
    f.b.switch_to_block(refuse);
    f.return_i32(102);
    f.b.switch_to_block(read);
    let selector = f.load(I64, argv, 8);
    let length = f.value_call("strlen", I64, &[selector])?;
    let valid = f.b.ins().icmp_imm(IntCC::Equal, length, 8);
    let dispatch = f.b.create_block();
    f.b.ins().brif(valid, dispatch, &[], refuse, &[]);
    f.b.switch_to_block(dispatch);
    let word = f.load(I64, selector, 0);
    let selected = f.b.create_block();
    f.b.append_block_param(selected, I64);
    for (index, entry) in entries.iter().enumerate() {
        let bytes = test_selector(index)?.into_bytes().try_into().unwrap();
        let matches =
            f.b.ins()
                .icmp_imm(IntCC::Equal, word, i64::from_le_bytes(bytes));
        let next = f.b.create_block();
        let entry = address(f, *entry);
        f.b.ins()
            .brif(matches, selected, &[entry.into()], next, &[]);
        f.b.switch_to_block(next);
    }
    f.b.ins().jump(refuse, &[]);
    f.b.switch_to_block(selected);
    let entry = f.b.block_params(selected)[0];
    for (index, (request, _, _)) in plan.exec.iter().enumerate() {
        let offset = i32::try_from((index + 2) * 8).map_err(error)?;
        let actual = f.load(I64, argv, offset);
        let approved = f.string(format!("--hirsel-exec={request}").as_bytes())?;
        // The slab host has a fixed import set.
        let compare = f.b.create_block();
        f.b.append_block_param(compare, I64);
        let matched = f.b.create_block();
        let next = f.b.create_block();
        let zero = f.constant(0);
        f.b.ins().jump(compare, &[zero.into()]);
        f.b.switch_to_block(compare);
        let index = f.b.block_params(compare)[0];
        let actual_ptr = f.b.ins().iadd(actual, index);
        let approved_ptr = f.b.ins().iadd(approved, index);
        let actual_byte = f.load(I8, actual_ptr, 0);
        let approved_byte = f.load(I8, approved_ptr, 0);
        let equal = f.b.ins().icmp(IntCC::Equal, actual_byte, approved_byte);
        f.b.ins().brif(equal, matched, &[], refuse, &[]);
        f.b.switch_to_block(matched);
        let index = f.b.ins().iadd_imm_u(index, 1);
        f.b.ins()
            .brif(approved_byte, compare, &[index.into()], next, &[]);
        f.b.switch_to_block(next);
    }
    Ok(entry)
}

fn argv(f: &mut Code<'_, '_>, argv: Value, args: Value, n: Value) -> Result<()> {
    let head = f.b.create_block();
    let body = f.b.create_block();
    let done = f.b.create_block();
    f.b.append_block_param(head, I64);
    let zero = f.constant(0);
    f.b.ins().jump(head, &[zero.into()]);
    f.b.switch_to_block(head);
    let i = f.b.block_params(head)[0];
    let more = f.b.ins().icmp(IntCC::UnsignedLessThan, i, n);
    f.b.ins().brif(more, body, &[], done, &[]);
    f.b.switch_to_block(body);
    let offset = f.b.ins().ishl_imm_u(i, 3);
    let address = f.b.ins().iadd(argv, offset);
    let argument = f.load(I64, address, 8);
    let len = f.value_call("strlen", I64, &[argument])?;
    let offset = f.b.ins().ishl_imm_u(i, 4);
    let view = f.b.ins().iadd(args, offset);
    f.store(argument, view, 0);
    f.store(len, view, 8);
    let next = f.b.ins().iadd_imm_u(i, 1);
    f.b.ins().jump(head, &[next.into()]);
    f.b.switch_to_block(done);
    Ok(())
}

pub mod launch_config {
    use super::super::*;
    use hirsel_core_ids::launch::GrantKind;
    use hirsel_core_layout::ObjectFormat;
    use hirsel_core_net::{GrantRule, LaunchBinding, LaunchParameter, LaunchPlan, UnixDirection};
    use hirsel_launch::{
        ELF_SECTION, MACHO_SEGMENT_SECTION, PlacesService, SealedGrant, SealedSlot, Services,
    };
    use serde::{Deserialize, Serialize};

    #[derive(Serialize)]
    enum SealedBinding<'a> {
        Other,
        Cores(u32),
        ClassChild,
        OwningHub(&'a str),
        Places,
    }

    #[derive(Serialize)]
    struct SealedParam<'a> {
        kind: u8,
        name: &'a str,
        granted: bool,
        binding: SealedBinding<'a>,
    }

    #[derive(Default, Serialize)]
    struct EvalReq<'a> {
        op: u8,
        has_replay: bool,
        has_net_rules: bool,
        has_unix_roots: bool,
        uses_places_stream: bool,
        has_exec: bool,
        resolver_needed: bool,
        place: bool,
        place_allowance: Option<u64>,
        params: Vec<SealedParam<'a>>,
    }

    #[derive(Deserialize)]
    struct SealedEval {
        output_streams_only: bool,
        designates_compiler: bool,
        cores: Option<u32>,
        handover: Option<(u16, u16, bool)>,
        places: Option<PlacesService>,
        launch_word: u64,
        emit_services: bool,
    }

    fn kind_tag(kind: GrantKind) -> u8 {
        match kind {
            GrantKind::Args => 1,
            GrantKind::Stdout => 2,
            GrantKind::Stderr => 3,
            GrantKind::Stdin => 4,
            GrantKind::Process => 5,
            GrantKind::Net => 6,
            GrantKind::Handover => 7,
            GrantKind::Foreign => 8,
            GrantKind::Compiler => 9,
            GrantKind::Seed => 10,
            _ => 0,
        }
    }

    fn seal_params(parameters: &[LaunchParameter]) -> Vec<SealedParam<'_>> {
        parameters
            .iter()
            .map(|p| SealedParam {
                kind: kind_tag(p.kind()),
                name: &p.name,
                granted: p.is_granted(),
                binding: match &p.binding {
                    LaunchBinding::Cores(Some(c)) => SealedBinding::Cores(*c),
                    LaunchBinding::DelegatedPlaces(_) | LaunchBinding::Hub(Some(_)) => {
                        SealedBinding::ClassChild
                    }
                    LaunchBinding::ChildCall(Some((m, _))) => SealedBinding::OwningHub(m),
                    LaunchBinding::Places => SealedBinding::Places,
                    _ => SealedBinding::Other,
                },
            })
            .collect()
    }

    fn run<T: serde::de::DeserializeOwned>(
        request: &impl Serialize,
    ) -> std::result::Result<T, String> {
        let encoded =
            hirsel_core_ids::encoding::encode_fixed(request).expect("encode launch_config request");
        let reply = hirsel_core_eval::validate::run_program(
            "hirsel.launch-config.v1",
            include_bytes!(concat!("../../launch-config.", "ir")),
            include_bytes!(concat!("../../launch-config.", "digest")),
            encoded,
        )
        .expect("sealed launch_config program");
        hirsel_core_ids::encoding::read_fixed::<std::result::Result<T, String>>(&reply)
            .expect("decode launch_config reply")
    }

    impl Plan<'_> {
        pub(in crate::native_entry) fn output_streams_only(&self) -> bool {
            run::<SealedEval>(&EvalReq {
                has_replay: self.replay.is_some(),
                has_net_rules: !self.net_rules.is_empty(),
                has_unix_roots: !self.unix_roots.is_empty(),
                params: seal_params(self.parameters),
                ..Default::default()
            })
            .expect("valid launch_config eval")
            .output_streams_only
        }

        pub(in crate::native_entry) fn designates_compiler(&self) -> bool {
            run::<SealedEval>(&EvalReq {
                has_replay: self.replay.is_some(),
                params: seal_params(self.parameters),
                ..Default::default()
            })
            .expect("valid launch_config eval")
            .designates_compiler
        }
    }

    fn sealed_grants(parameters: &[LaunchParameter]) -> Vec<SealedGrant> {
        use hirsel_core_net::{CredSource, SecretSource, bound_cred_grants, bound_secret_grants};
        let secrets = bound_secret_grants(parameters)
            .enumerate()
            .filter_map(|(i, grant)| {
                let grant = grant?;
                let SecretSource::Sealed(name) = grant.source() else {
                    return None;
                };
                Some(SealedGrant {
                    slot: SealedSlot::Secret(i as u32),
                    name: name.clone(),
                    policy: grant.policy().text(),
                })
            });
        let creds = bound_cred_grants(parameters)
            .enumerate()
            .filter_map(|(i, grant)| {
                let grant = grant?;
                let CredSource::Sealed(name) = grant.source() else {
                    return None;
                };
                Some(SealedGrant {
                    slot: SealedSlot::Cred(i as u32),
                    name: name.clone(),
                    policy: grant.policy().text(),
                })
            });
        secrets.chain(creds).collect()
    }

    /// What a launch of `plan` needs from its launcher, as a linked image's launch section
    /// records it.
    pub fn services(plan: &LaunchPlan) -> Services {
        let evaluated = run::<SealedEval>(&EvalReq {
            uses_places_stream: plan.uses_places_stream(),
            params: seal_params(&plan.parameters),
            ..Default::default()
        })
        .expect("valid launch_config eval");
        Services {
            sealed: sealed_grants(&plan.parameters),
            handover: evaluated.handover,
            cores: evaluated.cores,
            resolver: super::super::resolver::from_grants(
                &plan.net_rules,
                plan.cred_grants().flatten(),
            ),
            compiler: evaluated.designates_compiler,
            places: evaluated.places,
            exec: false,
        }
    }

    /// Only the direct service build can claim the reload input. Grant labels and
    /// a program argument alone must never change another image's HUP disposition.
    pub(in crate::native_entry) fn front_reload_stdin(
        identity: &str,
        launch: &LaunchPlan,
        options: &NativeOptions,
    ) -> bool {
        let is_linux = match Target::from_triple(&options.target) {
            Some(target) => match target.os() {
                hirsel_core_layout::Os::Linux => true,
                hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => false,
            },
            None => false,
        };
        let grants: Vec<_> = launch
            .parameters
            .iter()
            .map(|p| (kind_tag(p.kind()), p.name.as_str(), p.is_granted()))
            .collect();
        let endpoints: Vec<_> = launch
            .net_rules
            .iter()
            .filter_map(|r| match r {
                GrantRule::Unix(u) if u.direction == UnixDirection::Listen => u.endpoint(),
                _ => None,
            })
            .collect();
        run::<bool>(&(
            1u8,
            identity,
            options.standalone,
            options.output_kind == hirsel_core_layout::OutputKind::Executable,
            options.replay.is_some(),
            is_linux,
            grants,
            endpoints,
        ))
        .expect("valid front_reload_stdin eval")
    }

    pub(crate) fn cores(parameters: &[LaunchParameter]) -> Option<u32> {
        run::<SealedEval>(&EvalReq {
            params: seal_params(parameters),
            ..Default::default()
        })
        .expect("valid launch_config eval")
        .cores
    }

    pub(in crate::native_entry) fn emit(
        object: &mut ObjectModule,
        format: ObjectFormat,
        plan: &Plan<'_>,
    ) -> Result<DataId> {
        let word = object.declare_anonymous_data(false, false).map_err(error)?;
        let mut data = DataDescription::new();
        let ceiling = if plan.replay.is_none() {
            crate::native_entry::resolver::from_grants(
                plan.net_rules,
                hirsel_core_net::bound_cred_grants(plan.parameters).flatten(),
            )
        } else {
            Default::default()
        };
        let evaluated = run::<SealedEval>(&EvalReq {
            has_replay: plan.replay.is_some(),
            has_net_rules: !plan.net_rules.is_empty(),
            has_unix_roots: !plan.unix_roots.is_empty(),
            uses_places_stream: plan.uses_places_stream(),
            has_exec: !plan.exec.is_empty(),
            resolver_needed: ceiling.needed(),
            place: plan.place,
            place_allowance: plan.place_allowance,
            params: seal_params(plan.parameters),
            ..Default::default()
        })?;
        let mut bytes = evaluated.launch_word.to_le_bytes().to_vec();
        let sealed = if plan.place && plan.replay.is_none() {
            sealed_grants(plan.parameters)
        } else {
            Vec::new()
        };
        if evaluated.emit_services || !sealed.is_empty() {
            let services = Services {
                sealed,
                handover: evaluated.handover,
                cores: evaluated.cores,
                resolver: ceiling,
                compiler: evaluated.designates_compiler,
                places: evaluated.places,
                exec: !plan.exec.is_empty(),
            };
            serde_json::to_writer(&mut bytes, &services).map_err(error)?;
        }
        data.define(bytes.into_boxed_slice());
        data.set_align(8);
        data.set_custom_section(match format {
            ObjectFormat::Elf => ELF_SECTION,
            ObjectFormat::MachO => MACHO_SEGMENT_SECTION,
        });
        object.define_data(word, &data).map_err(error)?;
        Ok(word)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sealed_launch_config_evaluates_word_and_front_reload_policy() {
            let eval = run::<SealedEval>(&EvalReq {
                place: true,
                place_allowance: Some(64),
                ..Default::default()
            })
            .unwrap();
            assert!(eval.output_streams_only && !eval.designates_compiler && !eval.emit_services);
            assert_eq!(eval.launch_word, 65);
            assert!(
                run::<SealedEval>(&EvalReq {
                    place: true,
                    place_allowance: Some(u64::MAX),
                    ..Default::default()
                })
                .is_err()
            );
            let reload = run::<bool>(&(
                1u8,
                "hirsel.ai/front@1/main/main",
                true,
                true,
                false,
                true,
                vec![
                    (kind_tag(GrantKind::Stdin), "reload_wake", true),
                    (kind_tag(GrantKind::Process), "p", true),
                    (kind_tag(GrantKind::Net), "n", true),
                ],
                vec![("control", "reload.sock")],
            ))
            .unwrap();
            assert!(reload);
        }
    }
}
