"""Desktop runtime archive and Darwin archive law rules."""

load("@root//tools/toolchain-dist:product.bzl", "RUNTIME_TARGETS")
load(":platforms.bzl", "budget_constraint", "test_budget_name", "test_executor", "test_request")
load("@toolchains//:apple.bzl", "APPLE_TARGETS")

def runtime_target_key(triple):
    """A runtime target's name in aliases and sub-targets.

    Linux targets keep their architecture, so `[x86_64]` and `[aarch64]` mean
    Linux; any other target is named by its whole triple.
    """
    if triple.endswith("-unknown-linux-gnu"):
        return triple.split("-")[0]
    return triple

_COMPONENT = "libhirsel_data_decode_component.a"

def _companion(ctx, target):
    key = runtime_target_key(target)
    return ctx.attrs._decode[DefaultInfo].sub_targets[key][DefaultInfo].default_outputs[0]

def _darwin_law(ctx, kit, args = []):
    # A law over the Darwin archives: `<law> KIT LLVM ARCHIVE...`.
    command = cmd_args(
        "python3", ctx.attrs._law, kit, ctx.attrs._llvm[DefaultInfo].default_outputs[0],
        args,
        [archive[DefaultInfo].default_outputs[0] for archive in ctx.attrs.archives],
    )
    return [DefaultInfo(), ExternalRunnerTestInfo(
        type = "custom", command = [command], labels = ["gate"],
        run_from_project_root = True, use_project_relative_paths = True,
        supports_test_execution_caching = True,
        default_executor = test_executor(int(ctx.attrs.request[0]), int(ctx.attrs.request[1]), ctx.attrs.request[2]),
    )]

# The Darwin durability ban (STORE-SPEC §3.3c): no member of a Darwin runtime
# archive references fsync or fdatasync. It runs on Linux over the archive
# itself, so it holds for members no Linux test links.
_darwin_sync_ban = rule(
    impl = lambda ctx: _darwin_law(ctx, ctx.attrs._kit),
    attrs = {
        "archives": attrs.list(attrs.dep()),
        "request": attrs.list(attrs.string()),
        "_law": attrs.source(default = "//tools/buck2/native-toolchain:darwin_sync_ban.py"),
        # The law reads its banned names from the link kit's script.
        "_kit": attrs.source(default = "//tools/buck2/native-toolchain:link_kit.py"),
        "_llvm": attrs.dep(default = "//tools/buck2/native-toolchain:llvm"),
    },
)

# The Darwin import law: each Darwin runtime archive, linked from its
# `_hirsel*` roots with -dead_strip against the link kit's stubs, imports only
# names on Hirsel's Darwin allowlists. It runs on Linux with the kit's Mach-O
# ld.lld, so a Darwin import is checked before any Mac links one.
_darwin_import_law = rule(
    impl = lambda ctx: _darwin_law(ctx, ctx.attrs._kit[DefaultInfo].default_outputs[0], [APPLE_TARGETS["macos"]["triple"]]),
    attrs = {
        "archives": attrs.list(attrs.dep()),
        "request": attrs.list(attrs.string()),
        "_law": attrs.source(default = "//tools/buck2/native-toolchain:darwin_import_law.py"),
        "_kit": attrs.dep(default = "//tools/buck2/native-toolchain:kit"),
        "_llvm": attrs.dep(default = "//tools/buck2/native-toolchain:llvm"),
    },
)

def _desktop_archives_impl(ctx):
    targets = {
        "x86_64-unknown-linux-gnu": "linux-x86_64",
        "aarch64-unknown-linux-gnu": "linux-arm64",
    }
    darwin = APPLE_TARGETS["macos"]["triple"]
    if not ctx.attrs.apple:
        targets[darwin] = "darwin-arm64"
    output = ctx.actions.declare_output("runtime", dir = True)
    ctx.actions.run(
        cmd_args(
            "/bin/bash", "-c",
            'llvm=$(realpath "$1"); shift; export PATH="$llvm/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$llvm/lib"; exec /bin/bash "$@"',
            "sh", ctx.attrs._llvm, ctx.attrs.script, ctx.attrs._builder, output.as_output(),
            "--slot", ctx.attrs.slot, targets.values(),
            hidden = ctx.attrs.sources + ctx.attrs._tls[DefaultInfo].default_outputs,
        ),
        category = "desktop_runtime",
        identifier = ctx.attrs.slot,
    )
    entries = {}
    views = {}
    for triple in RUNTIME_TARGETS:
        key = runtime_target_key(triple)
        component = _companion(ctx, triple)
        if triple == darwin and ctx.attrs.apple:
            archive = ctx.attrs.apple[DefaultInfo].sub_targets[key][DefaultInfo].default_outputs[0]
        else:
            raw = output.project("libhirsel_rt_" + targets[triple].replace("-", "_") + ".a")
            archive = ctx.actions.declare_output(triple + "/libhirsel_core_rt.a")
            ctx.actions.run(
                cmd_args(
                    "python3", ctx.attrs._parts, "--llvm", ctx.attrs._llvm,
                    "--role", "desktop", "--archive", raw, "--output", archive.as_output(),
                    "--component", component, "--table", ctx.attrs.table, "--adapter", ctx.attrs.adapter,
                ),
                category = "desktop_runtime_seal",
                identifier = triple,
            )
            pair = ctx.actions.copied_dir("sealed/" + triple, {archive.basename: archive, _COMPONENT: component})
            archive = pair.project(archive.basename).with_associated_artifacts([pair])
        entries[triple + "/libhirsel_core_rt.a"] = archive
        entries[triple + "/" + _COMPONENT] = component
        views[key] = [DefaultInfo(default_output = archive)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir(ctx.label.name, entries), sub_targets = views)]

_desktop_archives = rule(
    impl = _desktop_archives_impl,
    attrs = {
        "slot": attrs.string(),
        "script": attrs.source(),
        "table": attrs.source(),
        "adapter": attrs.source(),
        "sources": attrs.list(attrs.source()),
        "apple": attrs.option(attrs.dep(), default = None),
        "_builder": attrs.source(default = "//:hirsel-runtime-build"),
        "_decode": attrs.dep(default = "//:hirsel-data-decode-component"),
        "_parts": attrs.source(default = "//tools/buck2:runtime_parts.py"),
        "_llvm": attrs.source(default = "//tools/buck2/native-toolchain:llvm"),
        "_tls": attrs.dep(default = "//runtime/hirsel-rt-tls:runtime-sources"),
    },
)

def hirsel_desktop_archives(name, **kwargs):
    _desktop_archives(name = name, script = "runtime/build.sh", table = "compiler/hirsel-source/witness.hirsel",
                      adapter = "runtime/hirsel-core-rt/bare/decode.hirsel", visibility = ["PUBLIC"], **kwargs)
    darwin = [":" + name + "[" + APPLE_TARGETS["macos"]["triple"] + "]"]
    _darwin_sync_ban(
        name = name + "-darwin-sync-ban", archives = darwin,
        request = [str(value) for value in test_request("darwin-sync-ban")],
        exec_compatible_with = [budget_constraint(test_budget_name("darwin-sync-ban"))],
    )
    _darwin_import_law(
        name = name + "-darwin-import-law", archives = darwin,
        request = [str(value) for value in test_request("darwin-import-law")],
        exec_compatible_with = [budget_constraint(test_budget_name("darwin-import-law"))],
    )
