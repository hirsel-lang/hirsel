"""The Direct target shells: real runtime programs linked by the pinned kit.

Each shell is its startup object, the shipped Core runtime archive and the
shell layout script, linked by the same pinned desktop link kit and recipe as
the Exec helper. A shell is a target kit input (`KitInput::TargetShell`); the
kit binds its `TargetShellDescriptor` digest, which
`hirsel_rt_host::native_kit::shell::read_shell_image` derives from these bytes.
"""

def _target_shells_impl(ctx):
    kit = ctx.attrs._kit[DefaultInfo].default_outputs[0]
    llvm = ctx.attrs._llvm[DefaultInfo].default_outputs[0]
    outputs = {}
    views = {}
    for triple, source in ctx.attrs.startup.items():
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
        ctx.actions.run(
            cmd_args("python3", ctx.attrs._link, kit, triple, runtime, shell.as_output(), startup, ctx.attrs.layout),
            category = "target_shell_link",
            identifier = triple,
        )
        outputs[name] = shell
        views[triple] = [DefaultInfo(default_output = shell)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir(ctx.label.name, outputs), sub_targets = views)]

hirsel_target_shells = rule(
    impl = _target_shells_impl,
    attrs = {
        "startup": attrs.dict(attrs.string(), attrs.source()),
        "runtimes": attrs.dict(attrs.string(), attrs.dep()),
        "layout": attrs.source(),
        "_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
        "_link": attrs.source(default = "root//tools/toolchain-dist:link_exec_helper.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
    },
)
