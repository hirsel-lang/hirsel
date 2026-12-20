"""The Direct target shells: real runtime programs linked by the pinned kit.

Each shell is its startup object, the matching runtime and the
shell layout script, linked by the same pinned desktop link kit and recipe as
the Exec helper. A shell is a target kit input (`KitInput::TargetShell`); the
kit binds its `TargetShellDescriptor` digest, which
`hirsel_rt_host::native_kit::shell::image::read_shell_image` derives from these bytes.
"""

# C signatures and aggregate fields in declaration order, using each target's
# normal LP64 psABI. ctx is Context*, ptr is a pointer, and the callback types
# are function pointers. Only the Exec variants add a data import.
# Pin the names and this inventory together in native_kit/shell/image.rs.
_TASK_LAYOUT = [
    "hirsel-direct-tasks-v2 linux-lp64 live",
    "Context(current_limit@0,events@8,steps@16,stack_limit@24,map_strong_key@96,site_owner@128,allocation_custody@136)",
    "Limit(available@0,outstanding@8) Bound(48,8) WorkCursor(48,8)",
    "Entry=u8(ctx,ptr,ptr) Body=u8(ctx,ptr,ptr) Clean=bool(ctx,ptr,ptr,ptr)",
    "Value=(u64,u64,u64,Clean) Layout=(Value,Value) Spawn=(ptr,u64,u8)",
    "Join=(u8,ptr,u8) TryJoin=(u8,ptr) Allocation=(ptr,u64,u64) Catch=(bool,u64)",
    "Cause=(ptr,u64,u64,u64) Cell(value@0,next@32,owner@40)",
    "Buffer=(ptr,u64,u64) IoError=(u8,u32) Outcome=(u64,IoError,u64,u8,u8)",
    "Process=(Outcome,u64,u64,u64)",
    "ChannelNew=(ptr,ptr,u64,u8) Transfer=(bool,u8) IsolateEnter=(bool,u64) IsolateCatch=(ptr,u8)",
]

_TASK_FUNCTIONS = {
    "alloc": "Allocation(ctx,ptr,u64,u64,u64,bool,u8)",
    "cancel": "void(ctx,ptr)",
    "cause_next": "ptr(ptr)",
    "cause_value": "ptr(ptr)",
    "causes_drop": "void(ptr)",
    "causes_take": "ptr(ctx)",
    "channel_new": "ChannelNew(ctx,u64,Value,u64)",
    "check_cancel": "u8(ctx,u64)",
    "data_decode": "u8(ctx,ptr,ptr,u64,u64,u64,u64,u64,u64,u64,u64,u64,ptr,u64)",
    "direct_yield": "bool(ctx)",
    "exec_signal": "Outcome(ctx,u64,u8,u64)",
    "exec_spawn": "Process(ctx,u64,ptr,ptr,ptr,ptr,ptr,u8,u16,u16,u64)",
    "exec_wait": "Outcome(ctx,u64,u8,u64,u64,u64)",
    "fail_causes": "u8(ctx,ptr)",
    "foreign_call": "u8(ctx,ptr,ptr,ptr,u64)",
    "foreign_cleanup": "void(ctx,ptr,ptr,u64)",
    "foreign_resolve": "ptr(ctx,ptr,ptr,ptr)",
    "frame_admit": "Allocation(ctx,u64,bool)",
    "frame_refund": "void(ctx,u64)",
    "free": "void(ptr,u64)",
    "free_box": "void(ctx,ptr,u64)",
    "free_value": "void(ctx,ptr,u64)",
    "host_clock": "Outcome(ctx,u8,u64,ptr,u8,u64)",
    "host_dir_entry": "Outcome(ctx,u8,u64,ptr,ptr,u64)",
    "host_dir_restrict": "Outcome(ctx,u64,u8,u64)",
    "host_recv_bounded": "Outcome(ctx,u64,ptr,u64,u8,u64,u64,u64)",
    "isolate_catch": "IsolateCatch(ctx)",
    "isolate_enter": "IsolateEnter(ctx)",
    "isolate_leave": "void(ctx)",
    "join": "Join(ctx,ptr,ptr,u64)",
    "limit_enter": "Allocation(ctx,u64)",
    "limit_exit": "void(ctx)",
    "main_error": "void(ctx,ptr,ptr,u64,ptr)",
    "os_run_output_streams": "u8(ptr,ptr,ptr,Entry)",
    "os_run_with_sources": "u8(ptr,ptr,ptr,Entry)",
    "os_run_without_digest": "u8(ptr,ptr,ptr,Entry)",
    "raise": "void(ctx,Cause)",
    "raise_builtin": "void(ctx,u8,u64)",
    "raise_capacity": "void(ctx,u64,u64,u64)",
    "raise_string": "void(ctx,u64,ptr,u64,u64)",
    "receive": "Transfer(ctx,ptr,ptr,u64)",
    "receiver_drop": "u8(ctx,ptr)",
    "receiver_release": "bool(ctx,ptr,ptr,u64)",
    "refund": "void(ptr,u64)",
    "refunds_drain": "void(ctx)",
    "release": "bool(ctx,ptr,ptr,u64)",
    "release_buffer": "bool(ctx,ptr,u64,ptr,Clean,u64)",
    "release_buffer_enqueue": "void(ptr,ptr,u64,ptr,Clean,u64)",
    "resource_release": "bool(ctx,ptr,Clean,u64,u64)",
    "resource_stage": "void(ptr,Clean,u64,ptr,u64)",
    "send": "Transfer(ctx,ptr,ptr,u64)",
    "sender_drop": "void(ptr)",
    "socket_drop": "void(ctx,u64)",
    "spawn": "Spawn(ctx,u64,u64,ptr,Body,Layout,u64)",
    "stack_out": "u8(ctx,u64)",
    "step_catch": "Catch(ctx)",
    "step_enter": "bool(ctx,ptr,u64)",
    "step_enter_at": "bool(ctx,ptr,u64,u64)",
    "step_enter_clamped": "u64(ctx,ptr,u64)",
    "step_leave": "void(ctx)",
    "step_out": "u8(ctx,u64)",
    "step_remaining": "u64(ctx)",
    "task_drop": "u8(ctx,ptr)",
    "task_release": "bool(ctx,ptr,ptr,u64)",
    "try_join": "TryJoin(ctx,ptr,ptr)",
    "try_receive": "u8(ptr,ptr)",
    "try_send": "u8(ptr,ptr)",
    "work_begin": "u8(ctx,ptr,u64,u64,u64,u64)",
    "work_next": "u8(ctx,ptr,u64)",
    "work_open": "u8(ctx,ptr,u64,u64,u64,u64)",
    "work_progress": "u8(ctx,ptr,u64,u64)",
    "work_steps": "u8(ctx,u64,u64,u64,u64)",
}

_NETWORK_LAYOUT = [
    "hirsel-direct-network-v1 linux-lp64 live",
    "LatestNew=(ptr,u64)",
    "AddressOutcome=(u64,IoError,u64,u8,u8,u64,u64,u16) StatOutcome=(Outcome,u64)",
    "View=(ptr,u64) Requirement=(u8,u64) SecretGrant=(View,View,View) UdpOptions=(u64,u64,u64,u64)",
    "NetRule=(u8,u8,u64,u64,u8,u8,u16,u16,ptr,u64,u8,[u8;32])",
    "OsConfig(312,8) root_limit@0,args@8,args_len@16,directories@24,directories_len@32,grant_mask@40,stdout_fd@48,stderr_fd@52",
    "parameters@56,parameters_len@64,net_rules@72,net_rules_len@80,target@88,secret_grants@128,secret_grants_len@136,workers@280",
    "ProcessConfig(grants@24,grants_len@32) Random=host_io/18",
] + _TASK_LAYOUT[1:]

_NETWORK_FUNCTIONS = {
    "args_get": "ptr(ctx,u64,u64)",
    "args_len": "u64(ctx,u64)",
    "channel_depth": "u64(ptr)",
    "entry_grant": "u64(ptr,u8,u64)",
    "host_accept": "AddressOutcome(ctx,u64,u8,u64,u64,u64)",
    "host_at": "Outcome(ctx,u8,u64,u64,ptr,u64)",
    "host_connect": "Outcome(ctx,u64,u8,u64,u64,u16,u8,u64,u64,u64)",
    "host_io": "Outcome(ctx,u8,u64,ptr,u8,u64)",
    "host_listen": "AddressOutcome(ctx,u64,u8,u64,u64,u16,u16,u64)",
    "host_op": "Outcome(ctx,u8,u64,ptr,u8,u64)",
    "host_recv_ready": "Outcome(ctx,u64,u8,u64,u64,u64)",
    "host_resolve": "Outcome(ctx,u64,ptr,ptr,u8,u64,u64,u64)",
    "host_send_pair": "Outcome(ctx,u64,ptr,ptr,u8,u64,u64,u64)",
    "host_sleep_until": "Outcome(ctx,u64,u64,u64)",
    "host_stat": "StatOutcome(ctx,u8,u64,ptr,u8,u64)",
    "host_udp_bind": "AddressOutcome(ctx,u64,u8,u64,u64,u16,ptr,u64)",
    "host_udp_bind_group": "AddressOutcome(ctx,u64,u8,u64,u64,u16,ptr,u16,u32,ptr,u64)",
    "host_udp_local_addr": "AddressOutcome(ctx,u64,u64)",
    "host_udp_open": "Outcome(ctx,u64,bool,ptr,u64)",
    "host_udp_recv": "Outcome(ctx,u64,ptr,ptr,u8,u64,u64,u64)",
    "host_udp_send": "Outcome(ctx,u64,ptr,ptr,u8,u64,u64,u64)",
    "host_udp_try_recv": "Outcome(ctx,u64,ptr,ptr,u64)",
    "hostfile_drop": "void(ctx,u64)",
    "latest_drop": "void(ctx,ptr)",
    "latest_handle": "ptr(ptr)",
    "latest_new": "LatestNew(ctx,ptr,Clean)",
    "latest_publish": "void(ctx,ptr,ptr)",
    "latest_read": "ptr(ptr)",
    "media_drop": "void(ctx,u64)",
    "net_join": "Outcome(ctx,u64,u64,u64)",
    "net_local_addr": "AddressOutcome(ctx,u64,u64)",
    "net_narrow_begin": "Outcome(ctx,u64,u64)",
    "net_narrow_end": "Outcome(ctx,u64,u64)",
    "net_narrow_resolve": "Outcome(ctx,u64,ptr,u64)",
    "net_peer_addr": "AddressOutcome(ctx,u64,u64)",
    "net_split": "Outcome(ctx,u64,u64)",
    "os_run": "u8(ptr,ptr,Entry)",
    "packet_mask": "Outcome(ctx,u64,ptr,u64,ptr,u64)",
    "packet_open": "Outcome(ctx,u64,u64,u64,ptr,u64,u64,ptr,u64)",
    "packet_open_into": "Outcome(ctx,u64,u64,u64,ptr,u64,u64,ptr,ptr,u64)",
    "packet_seal": "Outcome(ctx,u64,u64,ptr,u64,u64,ptr,u64)",
    "protected_invoke": "Outcome(ctx,ptr,ptr,u64,u64,ptr,ptr,u64,ptr,ptr,ptr,u64)",
    "schedule_application": "Outcome(ctx,u64,ptr,u64)",
    "schedule_finished": "Outcome(ctx,u64,u64,ptr,ptr,u64)",
    "schedule_header_mask": "Outcome(ctx,u64,u64,bool,u64)",
    "schedule_import_traffic": "Outcome(ctx,u64,u64,u64,u64)",
    "schedule_key_update": "Outcome(ctx,u64,bool,u64)",
    "schedule_next_opener": "Outcome(ctx,u64,u64)",
    "schedule_opener": "Outcome(ctx,u64,u64,u64)",
    "schedule_quic_initial": "Outcome(ctx,u64,ptr,u64)",
    "schedule_sealer": "Outcome(ctx,u64,u64,u64,u64,u64)",
    "schedule_space_info": "Outcome(ctx,u64,u64,u64)",
    "schedule_tls13": "Outcome(ctx,u64,u64,u64,u64,ptr,ptr,u64)",
    "schedule_tls13_pq": "Outcome(ctx,u64,u64,u64,u64,ptr,u64)",
    "schedule_verify_finished": "Outcome(ctx,u64,u64,ptr,ptr,u64)",
    "secret_aead_open": "Outcome(ctx,u64,u64,u8,ptr,u64,u64,ptr,ptr,ptr,u64)",
    "secret_aead_seal": "Outcome(ctx,u64,u64,u8,ptr,u64,u64,ptr,ptr,ptr,u64)",
    "secret_answer_server": "Outcome(ctx,u64,ptr,u64,ptr,u64)",
    "secret_derive_hkdf_sha256": "Outcome(ctx,u64,ptr,ptr,u64,ptr,u64)",
    "secret_derive_hmac_sha256": "Outcome(ctx,u64,ptr,ptr,ptr,u64)",
    "secret_drop": "void(ctx,u64)",
    "secret_finish_client": "Outcome(ctx,u64,ptr,u64)",
    "secret_hmac_sha256": "Outcome(ctx,u64,ptr,ptr,u64)",
    "secret_hmac_sha384": "Outcome(ctx,u64,ptr,ptr,u64)",
    "secret_jws_hmac_sign": "Outcome(ctx,u64,ptr,ptr,u64,u64)",
    "secret_jws_hmac_verify": "Outcome(ctx,u64,ptr,ptr,u64,u64)",
    "secret_key_share": "Outcome(ctx,u64,u64,ptr,u64)",
    "secret_narrow": "Outcome(ctx,u64,ptr,u64)",
    "secret_offer_client": "Outcome(ctx,u64,u64,ptr,u64)",
    "secret_seal": "Outcome(ctx,ptr,ptr,u64)",
    "secret_share": "u64(ctx,u64)",
    "secret_sign": "Outcome(ctx,u64,u64,u64,ptr,ptr,u64)",
    "secret_sign_key": "Outcome(ctx,u64,u64,ptr,ptr,u64)",
    "secret_sign_tls_server_verify": "Outcome(ctx,u64,u64,u64,ptr,ptr,u64)",
    "secret_ticket_key": "Outcome(ctx,u64,u64)",
    "secret_ticket_open": "Outcome(ctx,u64,ptr,ptr,ptr,u64)",
    "secret_ticket_seal": "Outcome(ctx,u64,u64,ptr,ptr,ptr,u64)",
    "secret_unwrap": "Outcome(ctx,u64,ptr,ptr,u64)",
    "secret_verify_hmac_sha256": "Outcome(ctx,u64,ptr,ptr,u64)",
    "secret_verify_hmac_sha384": "Outcome(ctx,u64,ptr,ptr,u64)",
    "secret_wrap": "Outcome(ctx,u64,u64,ptr,u64)",
    "tls_derive": "Outcome(ctx,u64,u64,u64,ptr,ptr,u64)",
    "tls_handshake_psk": "Outcome(ctx,u64,u64,u64,u64,ptr,ptr,u64,u64)",
    "tls_resumption_master": "Outcome(ctx,u64,ptr,u64)",
    "try_unwrap": "bool(ptr,bool)",
}

_SIM_LAYOUT = [
    "hirsel-direct-sim-v1 linux-lp64 live",
    "ConnNew=(ptr,ptr,u64,u8) SendOutcome=(u8,u8) ReceiveOutcome=(u64,u64)",
    "Growth=(ptr,u64) StaticFrozen=(ptr,u64)",
    "PostedNew=(ptr,ptr,u64) PostedSnapshot=(u64,ptr)",
    "Resize=(u64,u64)",
    "ReceiveUntil=(u8,u8)",
    "SharedNew=(ptr,u64) Cross=(u64,ptr,u64,u64,u64)",
    "SpawnEntry=(Body,u64,Layout,Cross,Cross) SpawnUnit=(ptr,u64,u64,u8)",
] + _NETWORK_LAYOUT[1:]

_SIM_FUNCTIONS = {
    "call_payload": "Outcome(ctx,u64,u64,ptr,u64)",
    "call_payload_prefix": "Outcome(ctx,u64,u64,u64,ptr,u64)",
    "call_word": "Outcome(ctx,u64,u64,u64)",
    "channel_sender": "ptr(ptr)",
    "client_drop": "void(ctx,ptr)",
    "clock_advance_to": "Outcome(ctx,u64,u64,u64)",
    "clock_advance_to_with_boot": "Outcome(ctx,u64,u64,u64,u64)",
    "clock_idle": "Outcome(ctx,u64,u64)",
    "clock_idle_armed": "Outcome(ctx,u64,u64)",
    "clock_set_wall": "Outcome(ctx,u64,u64,u64)",
    "conn_client": "ptr(ptr)",
    "conn_new": "ConnNew(ctx,u64,u64,ptr,u64,u64)",
    "conn_receive": "ReceiveOutcome(ctx,ptr,ptr,u64,bool)",
    "conn_receive_until": "ReceiveOutcome(ctx,ptr,ptr,u8,u64,u64,u64)",
    "conn_send": "SendOutcome(ctx,ptr,ptr,u64,bool)",
    "dest_id": "u64()",
    "finalizer_begin": "void(ctx,ptr)",
    "finalizer_end": "void(ctx,ptr)",
    "give_back": "Resize(ctx,u64)",
    "grow_cold": "Growth(ctx,ptr,u64,u64,u64,u64,u64,u64,u64,bool,u8)",
    "host_accept_unix": "Outcome(ctx,u64,u8,u64,u64,u64)",
    "host_connect_unix": "Outcome(ctx,u64,ptr,ptr,u8,u64,u64,u64)",
    "host_send_secret": "Outcome(ctx,u64,ptr,ptr,ptr,u8,u64,u64,u64)",
    "host_sleep_until_wall": "Outcome(ctx,u64,u64,u64)",
    "inbox_drop": "u8(ctx,ptr)",
    "null_walk": "void()",
    "port_fill": "Outcome(ctx,u64,u64,ptr,u64)",
    "port_next": "Outcome(ctx,u64,u64)",
    "port_reply": "Outcome(ctx,u64,u64,u64,u64,u64,u64,u64,u64,u64,u64)",
    "posted_new": "PostedNew(ctx,ptr)",
    "posted_publish": "u64(ctx,ptr,ptr)",
    "posted_publisher_drop": "void(ctx,ptr)",
    "posted_read": "PostedSnapshot(ptr)",
    "posted_read_if_newer": "PostedSnapshot(ptr,u64)",
    "posted_reader": "ptr(ptr)",
    "posted_reader_drop": "void(ctx,ptr)",
    "provide_clock": "Outcome(ctx,u64,u64,u64)",
    "provide_dir": "Outcome(ctx,u64,u64)",
    "provide_net": "Outcome(ctx,u64,u64)",
    "provide_random": "Outcome(ctx,u64,u64)",
    "provide_stderr": "Outcome(ctx,u64,u64,u64)",
    "provide_stdout": "Outcome(ctx,u64,u64,u64)",
    "receive_until": "ReceiveUntil(ctx,ptr,ptr,u8,u64,u64,u64)",
    "release_static_bytes": "void(u64)",
    "resource_alloc": "Allocation(ctx,u64,u64,u64,u64)",
    "resource_free": "void(ptr,u64)",
    "shared_new": "SharedNew(ctx,ptr,ptr,u64)",
    "shared_release": "void(ctx,ptr)",
    "shared_share": "ptr(ptr)",
    "spawn_unit": "SpawnUnit(ctx,u64,u64,ptr,ptr,u64)",
    "static_string": "StaticFrozen(ptr,u64)",
    "udp_fill_packets": "Outcome(ctx,u64,u64,ptr,u64)",
    "widen": "Resize(ctx,ptr,u64)",
}

_ARC_FUNCTIONS = {
    "arc_decrement_for_replay": "bool(ptr)",
    "counted_init": "void(ptr,bool)",
    "share": "void(ptr,bool)",
}

def _import_startup(ctx, triple, source):
    arc = ctx.attrs.variant == "arc"
    signatures = _ARC_FUNCTIONS if arc else _TASK_FUNCTIONS
    layout = ["hirsel-direct-arc-v1 linux-lp64 unobserved"] if arc else _TASK_LAYOUT
    sim = ctx.attrs.variant in ("sim", "sim-exec")
    if sim or ctx.attrs.variant == "network":
        signatures = dict(_TASK_FUNCTIONS, **_NETWORK_FUNCTIONS)
        signatures = dict(signatures, **_ARC_FUNCTIONS)
        layout = _NETWORK_LAYOUT
        if sim:
            signatures = dict(signatures, **_SIM_FUNCTIONS)
            layout = _SIM_LAYOUT
    functions = sorted(signatures)
    names = ["hirsel_core_" + name for name in functions]
    abi = layout + [name + " " + signatures[name] for name in functions]
    # Generate both tables from the same ordering. The signature section
    # stays outside the load image but inside the kit's image digest.
    lines = [
        ".set HIRSEL_TASKS, 1",
        cmd_args(source, format = '.include "{}"'),
        '.section .data.rel.ro.hirsel_host_imports,"awR",%progbits',
        ".p2align 3",
        "__hirsel_atom_host_imports:",
        "\n".join([".quad " + name for name in names]),
        ".size __hirsel_atom_host_imports, . - __hirsel_atom_host_imports",
        '.section .hirsel_host_names,"R",%progbits',
        '.ascii "' + "\\0".join(names) + '"',
        '.section .hirsel_task_abi,"R",%progbits',
        "\n".join(['.ascii "' + line + '\\n"' for line in abi]),
    ]
    if ctx.attrs.variant in ("exec", "sim-exec"):
        lines.extend([
            '.section .data.rel.ro.hirsel_exec_binding,"awR",%progbits',
            ".p2align 3",
            ".local __hirsel_atom_exec_binding",
            ".type __hirsel_atom_exec_binding,%object",
            "__hirsel_atom_exec_binding:",
            ".quad hirsel_core_os_exec_ops",
            ".size __hirsel_atom_exec_binding, 8",
            '.section .hirsel_exec_binding,"R",%progbits',
            '.ascii "v1:relro-object:hirsel_core_os_exec_ops"',
        ])
    return ctx.actions.write(triple + "/tasks.s", lines + [""], with_inputs = True)

def _target_shells_impl(ctx):
    kit = ctx.attrs._kit[DefaultInfo].default_outputs[0]
    llvm = ctx.attrs._llvm[DefaultInfo].default_outputs[0]
    outputs = {}
    views = {}
    for triple, source in ctx.attrs.startup.items():
        if ctx.attrs.variant != "base":
            source = _import_startup(ctx, triple, source)
        startup = ctx.actions.declare_output(triple + "/startup.o")
        ctx.actions.run(
            cmd_args(cmd_args(llvm, "/bin/clang", delimiter = ""), "--target=" + triple,
                     "-c", source, "-o", startup.as_output()),
            category = "target_shell_assemble",
            identifier = triple,
        )
        runtime = ctx.attrs.runtimes[triple][DefaultInfo].default_outputs[0]
        name = triple + "/hirsel-target-shell"
        shell = ctx.actions.declare_output(name)
        # LLD pads RELRO to the common page, while the data reservation starts
        # on MAXPAGESIZE. The two must meet even on a 64 KiB Linux target.
        options = ["-z", "common-page-size=65536"] if triple == "aarch64-unknown-linux-gnu" else []
        direct = ctx.attrs.variant in ("network", "sim")
        link_flags = ["--decode-component"] if ctx.attrs.variant in ("live", "exec", "sim-exec") else []
        args = cmd_args("python3", ctx.attrs._link)
        if direct:
            args.add(kit, triple, "-", shell.as_output(), startup, runtime, ctx.attrs.direct_layout, "-z", "now", "-z", "relro")
        else:
            args.add(link_flags, kit, triple, runtime, shell.as_output(), startup, ctx.attrs.layout)
        ctx.actions.run(
            args.add(options),
            category = "target_shell_link",
            identifier = triple,
        )
        outputs[name] = shell
        views[triple] = [DefaultInfo(default_output = shell)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir(ctx.label.name, outputs), sub_targets = views)]

hirsel_target_shells = rule(
    impl = _target_shells_impl,
    attrs = {
        "variant": attrs.enum(["base", "live", "exec", "network", "sim", "sim-exec", "arc"]),
        "startup": attrs.dict(attrs.string(), attrs.source()),
        "runtimes": attrs.dict(attrs.string(), attrs.dep()),
        "layout": attrs.source(),
        "direct_layout": attrs.source(),
        "_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
        "_link": attrs.source(default = "root//tools/toolchain-dist:link_exec_helper.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
    },
)
