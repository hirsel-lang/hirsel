"""Link the bare units into one relocatable runtime per Linux architecture."""

load("//tools/buck2:rust_rules.bzl", "SCRATCH_SH")

def _runtime_impl(ctx):
    sources = ctx.actions.copied_dir("runtime", {f.short_path: f for f in ctx.attrs.sources})
    builder = ctx.attrs._builder[DefaultInfo].default_outputs[0]
    kit = ctx.attrs._kit[DefaultInfo].default_outputs[0]
    tls = ctx.attrs._tls[DefaultInfo].default_outputs[0]
    objects = {}
    views = {}
    for arch in ["x86_64", "aarch64"]:
        obj = ctx.actions.declare_output(arch + "/runtime.o")
        ctx.actions.run(
            cmd_args(
                "/bin/bash", "-c", "set -eu; " + SCRATCH_SH +
                'bash "$1/components.sh" "$scratch" "$2" "$3/ld.lld" "$4" "$5"; cp "$scratch/runtime.o" "$6"',
                "bash", sources, builder, kit, arch, tls, obj.as_output(),
            ),
            category = "direct_runtime",
            identifier = arch,
        )
        objects[arch + "/runtime.o"] = obj
        views[arch] = [DefaultInfo(default_output = obj)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir("objects", objects), sub_targets = views)]

direct_runtime = rule(
    impl = _runtime_impl,
    attrs = {
        "sources": attrs.list(attrs.source()),
        "_builder": attrs.configured_dep(default = ("root//:hirsel-runtime-build", "root//tools/buck2:checked")),
        "_tls": attrs.dep(default = "root//runtime/hirsel-rt-tls:direct-signing"),
        "_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
    },
)
