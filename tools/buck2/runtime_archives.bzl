"""Core runtime archive, PIC staticlib, and Darwin archive law rules."""

load("@root//tools/toolchain-dist:product.bzl", "BUCK_HOST", "EMBED_RUNTIME_TARGETS", "RUNTIME_TARGETS")
load(":platforms.bzl", "budget_constraint", "test_budget_name", "test_executor", "test_request")
load("@toolchains//:apple.bzl", "APPLE_TARGETS")
load("@prelude//linking:link_info.bzl", "ArchiveLinkable", "LinkStrategy", "MergedLinkInfo", "ObjectsLinkable")
load("@prelude//rust:link_info.bzl", "RustLinkInfo", "dfs_dedupe_by_label")

def runtime_target_key(triple):
    """A runtime target's name in aliases and sub-targets.

    Linux targets keep their architecture, so `[x86_64]` and `[aarch64]` mean
    Linux; any other target is named by its whole triple.
    """
    if triple.endswith("-unknown-linux-gnu"):
        return triple.split("-")[0]
    return triple

def _pic_staticlib_archive(library):
    # The prelude's staticlib subtarget requests a non-PIC archive. Its native
    # static_pic link provider already names the bundled PIC staticlib, with
    # the same profile, assertions, panic policy and dependency feature graph.
    infos = library[MergedLinkInfo]._infos[LinkStrategy("static_pic")]
    for info in infos.traverse():
        for linkable in info.default.linkables:
            if isinstance(linkable, ArchiveLinkable):
                return linkable.archive.artifact
    fail("Rust native static_pic provider has no bundled archive")

_COMPONENT = "libhirsel_data_decode_component.a"

def _companion(ctx, target):
    key = runtime_target_key(target)
    return ctx.attrs._decode[DefaultInfo].sub_targets[key][DefaultInfo].default_outputs[0]

def bundle_runtime(ctx, library, path, role, keep_dwarf = False, strip_eh_frame = False, fixture = None, companion = None, provider = None):
    """`role` is `runtime_parts.py`'s: "program" for an archive the program link
    kit links into Hirsel images, "host" for a standalone host tool's main."""
    archive = ctx.actions.declare_output(path)
    command = cmd_args(
        "python3", ctx.attrs._parts, "--llvm", ctx.attrs._llvm[DefaultInfo].default_outputs[0],
        "--archive", _pic_staticlib_archive(library), "--output", archive.as_output(),
        "--role", role,
    )
    if provider:
        command.add("--native-object", provider)
    if companion:
        command.add("--component", companion, "--table", ctx.attrs._table, "--adapter", ctx.attrs._adapter)
    if keep_dwarf:
        command.add("--keep-dwarf")
    if strip_eh_frame:
        command.add("--strip-eh-frame")
    # Buck separates native link dependencies from rustc's bundled staticlib.
    # Include their PIC objects so this archive links outside Buck, as Cargo's
    # staticlib does.
    archives = {}
    objects = {}
    thin = {}
    native_links = dfs_dedupe_by_label(library[RustLinkInfo].native_link_deps)
    if fixture != None:
        native_links = native_links + [fixture[MergedLinkInfo]]
    for native in native_links:
        infos = native._infos.get(LinkStrategy("static_pic"))
        if infos == None:
            continue
        for info in infos.traverse():
            for linkable in info.default.linkables:
                if isinstance(linkable, ArchiveLinkable):
                    archives[linkable.archive.artifact] = None
                    for obj in linkable.archive.external_objects:
                        thin[obj] = None
                elif isinstance(linkable, ObjectsLinkable):
                    for obj in linkable.objects or []:
                        objects[obj] = None
                else:
                    fail("runtime staticlib has an unbundled native dependency: {}".format(linkable))
    for dependency in archives:
        command.add("--native-archive", dependency)
    for obj in objects:
        command.add("--native-object", obj)
    command.add(cmd_args(hidden = list(thin)))
    ctx.actions.run(command, category = "core_runtime_parts", identifier = path.replace("/", "-"))
    if companion:
        # Keep the pair together even after realpath resolves a Buck output.
        directory = ctx.actions.copied_dir("sealed/" + path.split("/")[0] if "/" in path else "sealed",
                                           {archive.basename: archive, _COMPONENT: companion})
        return directory.project(archive.basename).with_associated_artifacts([directory])
    return archive

_DECODE_INPUTS = {
    "_decode": attrs.dep(default = "//:hirsel-data-decode-component"),
    "_table": attrs.source(default = "root//:decode-operation-table"),
    "_adapter": attrs.source(default = "root//:decode-native-adapter"),
}

def _pic_staticlib_impl(ctx):
    archive = bundle_runtime(ctx, ctx.attrs.library, "libhirsel_core_rt.a", "program", fixture = ctx.attrs.fixture,
                             companion = _companion(ctx, BUCK_HOST), provider = ctx.attrs.provider)
    return [DefaultInfo(default_output = archive)]

_pic_staticlib = rule(
    impl = _pic_staticlib_impl,
    attrs = _DECODE_INPUTS | {
        "library": attrs.dep(providers = [MergedLinkInfo, RustLinkInfo]),
        "fixture": attrs.option(attrs.dep(providers = [MergedLinkInfo]), default = None),
        "provider": attrs.option(attrs.source(), default = None),
        "_parts": attrs.source(default = "//tools/buck2:runtime_parts.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
    },
)

def _fixture_provider(name, fixture, flags):
    native.cxx_library(
        name = name,
        srcs = [fixture],
        headers = {header: "crates/hirsel-core-rt/include/" + header for header in [
            "hirsel_core_rt.h",
            "hirsel_core_rt_host.h",
            "hirsel_core_rt_isolate.h",
            "hirsel_core_rt_sites.h",
            "hirsel_core_rt_tasks.h",
        ]} | {"fault_fixture.h": "core/tools/fault_fixture.h"},
        compiler_flags = flags,
        header_namespace = "",
        preferred_linkage = "static",
    )
    return ":" + name

def hirsel_pic_staticlib(name, library, fault_laws = False, fixture = None, fixture_flags = [], provider = None):
    if (fixture != None or provider != None) and not fault_laws:
        fail("a startup fixture requires the private fault runtime")
    if fixture != None:
        fixture = _fixture_provider(name + "-provider", fixture, fixture_flags)
    configured = name + "-panic-abort"
    native.configured_alias(
        name = configured,
        actual = library,
        platform = "root//tools/buck2:checked-fault-laws-panic-abort" if fault_laws else "root//tools/buck2:checked-panic-abort",
    )
    _pic_staticlib(name = name, library = ":" + configured,
                   fixture = fixture, provider = provider, visibility = ["PUBLIC"])

def hirsel_core_runtime_archives(name, library, archive_name, role, shipped = True, embed = False, host_bundle = False, linux_dwarf = False, profiling = False, fault_laws = False, fixture = None):
    """The Core runtime, in its own archive namespace on every runtime target.

    `role` is "program" for a runtime included in Hirsel executables or embed
    archives, which may carry no Mach-O initializers, or "host" for the main of
    a standalone host tool, which may carry them.

    Use the library's Cargo-resolved dependencies. A test fixture's archives
    (`shipped = False`) link only into tests, so the Darwin import law, which
    holds what a shipped program may import, does not cover them; the Darwin
    sync ban covers every archive.

    """
    platforms = EMBED_RUNTIME_TARGETS if embed else RUNTIME_TARGETS
    if fault_laws:
        if shipped or host_bundle or embed:
            fail("fault law archives are private program fixtures")
        platforms = {
            triple: platform + "-fault-laws"
            for triple, platform in RUNTIME_TARGETS.items()
            if triple.endswith("-unknown-linux-gnu") or triple.endswith("-apple-darwin")
        }
    if fixture != None and not fault_laws:
        fail("a startup fixture requires the private fault runtime")
    provider = _fixture_provider(name + "-provider", fixture, []) if fixture != None else None
    archives = {}
    fixtures = {}
    for triple, platform in platforms.items():
        if profiling and triple.endswith("-unknown-linux-gnu"):
            platform += "-prof"
        configured = name + "-" + runtime_target_key(triple)
        native.configured_alias(name = configured, actual = library, platform = platform)
        archives[triple] = ":" + configured
        if provider != None:
            native.configured_alias(name = configured + "-provider", actual = provider, platform = platform)
            fixtures[triple] = ":" + configured + "-provider"
    strip_eh_frame = role == "program" and not profiling
    _core_runtime_archives(name = name, archives = archives, archive_name = archive_name, role = role,
                           linux_dwarf = linux_dwarf, strip_eh_frame = strip_eh_frame, fixtures = fixtures, visibility = ["PUBLIC"])
    if host_bundle:
        # Selecting a subtarget of the full archive set still configures every runtime.
        _core_runtime_archives(name = name + "-host", archives = {BUCK_HOST: archives[BUCK_HOST]},
                               archive_name = archive_name, role = role, linux_dwarf = linux_dwarf, strip_eh_frame = strip_eh_frame)
        _core_runtime_archives(name = name + "-linux", archives = {
            triple: archive for triple, archive in archives.items() if triple.endswith("-unknown-linux-gnu")
        }, archive_name = archive_name, role = role, linux_dwarf = linux_dwarf, strip_eh_frame = strip_eh_frame)

    darwin = [triple for triple in platforms if triple.endswith("-apple-darwin")]
    if darwin:
        darwin_archives = [":" + name + "[" + runtime_target_key(triple) + "]" for triple in darwin]
        _darwin_sync_ban(
            name = name + "-darwin-sync-ban", archives = darwin_archives,
            request = [str(value) for value in test_request("darwin-sync-ban")],
            exec_compatible_with = [budget_constraint(test_budget_name("darwin-sync-ban"))],
        )
        if shipped:
            _darwin_import_law(
                name = name + "-darwin-import-law", archives = darwin_archives,
                request = [str(value) for value in test_request("darwin-import-law")],
                exec_compatible_with = [budget_constraint(test_budget_name("darwin-import-law"))],
            )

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

def _core_runtime_archives_impl(ctx):
    entries = {}
    views = {}
    for triple, dep in ctx.attrs.archives.items():
        companion = None
        if ctx.attrs.role == "program":
            companion = _companion(ctx, triple)
            entries[triple + "/" + _COMPONENT] = companion
        is_linux = triple.endswith("-unknown-linux-gnu")
        archive = bundle_runtime(ctx, dep, triple + "/" + ctx.attrs.archive_name, ctx.attrs.role,
                                 ctx.attrs.linux_dwarf and is_linux,
                                 strip_eh_frame = ctx.attrs.strip_eh_frame and is_linux,
                                 fixture = ctx.attrs.fixtures.get(triple), companion = companion)
        entries[triple + "/" + ctx.attrs.archive_name] = archive
        views[runtime_target_key(triple)] = [DefaultInfo(default_output = archive)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir(ctx.label.name, entries), sub_targets = views)]

_core_runtime_archives = rule(
    impl = _core_runtime_archives_impl,
    attrs = _DECODE_INPUTS | {
        "archives": attrs.dict(attrs.string(), attrs.dep()),
        "fixtures": attrs.dict(attrs.string(), attrs.dep(providers = [MergedLinkInfo]), default = {}),
        "archive_name": attrs.string(),
        "role": attrs.enum(["program", "host"]),
        "linux_dwarf": attrs.bool(default = False),
        "strip_eh_frame": attrs.bool(default = False),
        "_parts": attrs.source(default = "//tools/buck2:runtime_parts.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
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
