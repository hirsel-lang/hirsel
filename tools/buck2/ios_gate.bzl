"""iOS SDK gate package, Apple embed runtime and symbol fixture rules."""

load("@toolchains//:apple.bzl", "APPLE_TARGETS")

def _apple_embed_archives_impl(ctx):
    output = ctx.actions.declare_output(ctx.label.name, dir = True)
    ctx.actions.run(
        cmd_args(
            "/bin/bash", ctx.attrs.script, ctx.attrs._rt_build, output.as_output(), ctx.attrs.profile,
            ctx.attrs._components[DefaultInfo].default_outputs[0], ctx.attrs._llvm,
            hidden = ctx.attrs.sources + ctx.attrs._tls[DefaultInfo].default_outputs,
        ),
        category = "apple_embed_archives",
        identifier = ctx.attrs.profile,
    )
    views = {}
    for target in APPLE_TARGETS.values():
        triple = target["triple"]
        archive = output.project(triple + "/libhirsel_core_rt.a").with_associated_artifacts([output])
        views[triple] = [DefaultInfo(default_output = archive)]
    return [DefaultInfo(default_output = output, sub_targets = views)]

hirsel_apple_embed_archives = rule(
    impl = _apple_embed_archives_impl,
    attrs = {
        "profile": attrs.enum(["embed", "embed-gate"]),
        "sources": attrs.list(attrs.source()),
        "script": attrs.source(),
        "_rt_build": attrs.source(default = "//:hirsel-runtime-build"),
        "_components": attrs.dep(default = "//:hirsel-data-decode-component"),
        "_llvm": attrs.source(default = "//tools/buck2/native-toolchain:llvm"),
        "_tls": attrs.dep(default = "//runtime/hirsel-rt-tls:runtime-sources"),
    },
)

def _ios_gate_inputs_impl(ctx):
    entries = {}
    views = {}
    bundles = []
    for package in ("SimGate", "SimGateAlternate", "InputsGate", "CounterGate"):
        output = ctx.actions.declare_output("sdks/" + package, dir = True)
        # The probe packages link the gate's Pipe controls; CounterGate measures the shipping archive.
        embed = ctx.attrs._embed_gate if package != "CounterGate" else ctx.attrs._embed
        ctx.actions.run(
            cmd_args(
                "python3", ctx.attrs.script, package, output.as_output(),
                "--driver", ctx.attrs._driver,
                "--kit", ctx.attrs._kit,
                "--embed", embed,
                hidden = ctx.attrs.sources + ctx.attrs._llvm_libraries[DefaultInfo].default_outputs,
            ),
            env = {"HIRSEL_JOBS": "1"},
            category = "ios_swift_package",
            identifier = package,
        )
        bundles.append(output)
        entries[package] = output.project(package)
        views[package] = [DefaultInfo(default_output = entries[package], other_outputs = [output])]

    for target in APPLE_TARGETS.values():
        if target["family"] != "ios":
            continue
        triple = target["triple"]
        name = triple + ".o"
        output = ctx.actions.declare_output(name)
        ctx.actions.run(
            cmd_args("python3", ctx.attrs._link_kit_source, "symbol-fixture",
                     "--llvm", ctx.attrs._llvm, "--kit", ctx.attrs._kit,
                     "--target", triple, "--output", output.as_output()),
            category = "ios_symbol_fixture",
            identifier = triple,
        )
        entries[name] = output

    # SwiftPM resolves the content-addressed kernel next to each Place package.
    kernel_names = [bundle.project("kernel-name") for bundle in bundles]
    result = ctx.actions.declare_output("ios-artifacts", dir = True)

    def assemble(ctx, artifacts, outputs):
        names = [artifacts[name].read_string() for name in kernel_names]
        if any([name != names[0] for name in names]):
            fail("iOS gate packages generated different Swift kernels: " + str(names))
        files = dict(entries)
        files[names[0]] = bundles[0].project(names[0])
        ctx.actions.copied_dir(outputs[result], files)

    ctx.actions.dynamic_output(dynamic = kernel_names, inputs = [], outputs = [result.as_output()], f = assemble)
    return [DefaultInfo(default_output = result, sub_targets = views)]

hirsel_ios_gate_inputs = rule(
    impl = _ios_gate_inputs_impl,
    attrs = {
        "sources": attrs.list(attrs.source()),
        "script": attrs.source(),
        "_driver": attrs.source(default = "//:hirsel-native"),
        "_kit": attrs.source(default = "//tools/buck2/native-toolchain:kit"),
        "_llvm": attrs.source(default = "//tools/buck2/native-toolchain:llvm"),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
        "_link_kit_source": attrs.source(default = "//tools/buck2/native-toolchain:link-kit-source"),
        "_embed": attrs.source(default = "//:apple-embed-archives"),
        "_embed_gate": attrs.source(default = "//:apple-embed-gate-archives"),
    },
)
