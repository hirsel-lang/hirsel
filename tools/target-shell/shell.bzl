"""The Direct target shells: real runtime programs linked by the pinned kit.

Each shell is its startup object, the base Core runtime archive and the
shell layout script, linked by the same pinned desktop link kit and recipe as
the Exec helper. A shell is a target kit input (`KitInput::TargetShell`); the
kit binds its `TargetShellDescriptor` digest, which
`hirsel_rt_host::native_kit::shell::image::read_shell_image` derives from these bytes.
"""

# C signatures and aggregate fields in declaration order, using each target's
# normal LP64 psABI. ctx is Context*, ptr is a pointer, and the callback types
# are function pointers. Only the Exec variant adds a data import.
# Pin the names and this inventory together in native_kit/shell/image.rs.
_TASK_LAYOUT = [
    "hirsel-direct-tasks-v1 linux-lp64 live",
    "Context(current_limit@0,events@8,steps@16,site_owner@128,allocation_custody@136)",
    "Limit(available@0,outstanding@8) Bound(48,8) WorkCursor(48,8)",
    "Entry=u8(ctx,ptr,ptr) Body=u8(ctx,ptr,ptr) Clean=bool(ctx,ptr,ptr,ptr)",
    "Value=(u64,u64,u64,Clean) Layout=(Value,Value) Spawn=(ptr,u64,u8)",
    "Join=(u8,ptr,u8) TryJoin=(u8,ptr) Allocation=(ptr,u64,u64) Catch=(bool,u64)",
    "Cause=(ptr,u64,u64,u64) Cell(value@0,next@32,owner@40)",
    "Buffer=(ptr,u64,u64) IoError=(u8,u32) Outcome=(u64,IoError,u64,u8,u8)",
    "Process=(Outcome,u64,u64,u64)",
]

_TASK_FUNCTIONS = {
    "alloc": "Allocation(ctx,ptr,u64,u64,u64,bool,u8)",
    "cancel": "void(ctx,ptr)",
    "cause_next": "ptr(ptr)",
    "cause_value": "ptr(ptr)",
    "causes_drop": "void(ptr)",
    "causes_take": "ptr(ctx)",
    "check_cancel": "u8(ctx,u64)",
    "exec_signal": "Outcome(ctx,u64,u8,u64)",
    "exec_spawn": "Process(ctx,u64,ptr,ptr,ptr,ptr,ptr,u8,u16,u16,u64)",
    "exec_wait": "Outcome(ctx,u64,u8,u64,u64,u64)",
    "fail_causes": "u8(ctx,ptr)",
    "frame_admit": "Allocation(ctx,u64,bool)",
    "frame_refund": "void(ctx,u64)",
    "free": "void(ptr,u64)",
    "free_box": "void(ctx,ptr,u64)",
    "free_value": "void(ctx,ptr,u64)",
    "host_clock": "Outcome(ctx,u8,u64,ptr,u8,u64)",
    "host_recv_bounded": "Outcome(ctx,u64,ptr,u64,u8,u64,u64,u64)",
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
    "refund": "void(ptr,u64)",
    "refunds_drain": "void(ctx)",
    "release": "bool(ctx,ptr,ptr,u64)",
    "release_buffer": "bool(ctx,ptr,u64,ptr,Clean,u64)",
    "release_buffer_enqueue": "void(ptr,ptr,u64,ptr,Clean,u64)",
    "resource_release": "bool(ctx,ptr,Clean,u64,u64)",
    "resource_stage": "void(ptr,Clean,u64,ptr,u64)",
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
    "work_begin": "u8(ctx,ptr,u64,u64,u64,u64)",
    "work_next": "u8(ctx,ptr,u64)",
    "work_open": "u8(ctx,ptr,u64,u64,u64,u64)",
    "work_progress": "u8(ctx,ptr,u64,u64)",
    "work_steps": "u8(ctx,u64,u64,u64,u64)",
}

_ARC_FUNCTIONS = {
    "arc_decrement_for_replay": "bool(ptr)",
    "counted_init": "void(ptr,bool)",
    "share": "void(ptr,bool)",
}

def _import_startup(ctx, triple, source):
    if ctx.attrs.variant == "empty":
        lines = [
            ".set HIRSEL_TASKS, 1",
            cmd_args(source, format = '.include "{}"'),
            '.section .data.rel.ro.hirsel_host_imports,"awR",%progbits',
            ".p2align 3",
            "__hirsel_atom_host_imports:",
            ".size __hirsel_atom_host_imports, 0",
            '.section .hirsel_host_names,"R",%progbits',
            '.section .hirsel_task_abi,"R",%progbits',
            '.ascii "hirsel-direct-empty-v1 linux-lp64 empty\\n"',
        ]
        return ctx.actions.write(triple + "/empty.s", lines + [""], with_inputs = True)
    arc = ctx.attrs.variant == "arc"
    signatures = _ARC_FUNCTIONS if arc else _TASK_FUNCTIONS
    layout = ["hirsel-direct-arc-v1 linux-lp64 unobserved"] if arc else _TASK_LAYOUT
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
    if ctx.attrs.variant == "exec":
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
    empty = ctx.attrs.variant == "empty"
    if empty and ctx.attrs.runtimes:
        fail("empty target shell must not take a runtime archive")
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
        runtime = "-" if empty else ctx.attrs.runtimes[triple][DefaultInfo].default_outputs[0]
        name = triple + "/hirsel-target-shell"
        shell = ctx.actions.declare_output(name)
        # LLD pads RELRO to the common page, while the data reservation starts
        # on MAXPAGESIZE. The two must meet even on a 64 KiB Linux target.
        options = ["-z", "common-page-size=65536"] if triple == "aarch64-unknown-linux-gnu" else []
        if empty:
            link_map = ctx.actions.declare_output(triple + "/link.map")
            options.append(cmd_args(link_map.as_output(), format = "-Map={}"))
            outputs[triple + "/link.map"] = link_map
            views[triple + ".map"] = [DefaultInfo(default_output = link_map)]
        ctx.actions.run(
            cmd_args("python3", ctx.attrs._link, kit, triple, runtime, shell.as_output(), startup, ctx.attrs.layout, options),
            category = "target_shell_link",
            identifier = triple,
        )
        outputs[name] = shell
        views[triple] = [DefaultInfo(default_output = shell)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir(ctx.label.name, outputs), sub_targets = views)]

hirsel_target_shells = rule(
    impl = _target_shells_impl,
    attrs = {
        "variant": attrs.enum(["base", "live", "exec", "arc", "empty"]),
        "startup": attrs.dict(attrs.string(), attrs.source()),
        "runtimes": attrs.dict(attrs.string(), attrs.dep(), default = {}),
        "layout": attrs.source(),
        "_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
        "_link": attrs.source(default = "root//tools/toolchain-dist:link_exec_helper.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
    },
)
