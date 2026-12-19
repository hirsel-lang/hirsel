"""Toolchain distribution, core image, fixture cache, and package bundle rules."""

load("@root//tools/toolchain-dist:product.bzl", "BUCK_HOST", "BUILT_HELPERS", "EMBED_RUNTIME_TARGETS", "EXEC_HELPER_TARGETS", "RUNTIME_TARGETS")
load(":compiler_pair.bzl", "guest_files", "plans_files")
load(":platforms.bzl", "budget_constraint", "pool_budget_name")
load(":exec_sizes.bzl", "SPECIAL_REQUESTS")
load(":rust_rules.bzl", "DIST_BOLT", "SCRATCH_SH")
load(":script_tests.bzl", _HCFG_LIB = "HCFG_LIB")
load(":runtime_archives.bzl", "runtime_target_key", _bundle_runtime = "bundle_runtime")
load("@toolchains//:apple.bzl", "APPLE_TARGETS")
load("@prelude//linking:link_info.bzl", "MergedLinkInfo")
load("@prelude//rust:link_info.bzl", "RustLinkInfo")

PRODUCT_MEMORY_LIMIT = "2G"

# The Linux pool executes x86_64 tools. Cross-assembled ARM64 installations run
# the host x86_64 compiler while shipping the target ARM64 compiler, engine,
# linker, and link kit without executing any foreign-arch binary.
ARM_DIST_CROSS = "root//tools/buck2:dist_floor_arm"
ARM_DIST_BUILDER = "root//tools/buck2:dist-floor-x86_64"
if BUCK_HOST == "x86_64-unknown-linux-gnu":
    DIST_LINK_KIT = select({ARM_DIST_CROSS: "root//tools/buck2/native-toolchain:kit-dist-arm64",
                            "DEFAULT": "root//tools/buck2/native-toolchain:kit"})
else:
    DIST_LINK_KIT = "root//tools/buck2/native-toolchain:kit"

def _arm_cross_dep(dep):
    return select({ARM_DIST_CROSS: (dep, ARM_DIST_BUILDER), "DEFAULT": dep}) if BUCK_HOST == "x86_64-unknown-linux-gnu" else dep

def _arm_cross_option(dep):
    return select({ARM_DIST_CROSS: (dep, ARM_DIST_BUILDER), "DEFAULT": None}) if BUCK_HOST == "x86_64-unknown-linux-gnu" else None

def _arm_cross_value(arm, default = None):
    return select({ARM_DIST_CROSS: arm, "DEFAULT": default}) if BUCK_HOST == "x86_64-unknown-linux-gnu" else default

def _product_rule(product, category, **kwargs):
    request = SPECIAL_REQUESTS[category]
    budget = [budget_constraint(pool_budget_name(*request))]
    product(
        product_jobs = request[0],
        exec_compatible_with = budget,
        **kwargs
    )

def _product_env(ctx):
    return {"HIRSEL_MEMORY_LIMIT": PRODUCT_MEMORY_LIMIT, "HIRSEL_JOBS": str(ctx.attrs.product_jobs), "HIRSEL_NO_RESIDENT": "1"}

def _check_release_inputs(ctx):
    if ctx.attrs.fault_inputs:
        fail("release package includes hirsel_fault_laws: {}".format([dep.label for dep in ctx.attrs.fault_inputs]))

def _fault_inputs(labels):
    # A query follows the configured target's dependency closure. Output selectors
    # such as [x86_64] select a provider and are not part of a query target.
    targets = [label.split("[")[0] for label in labels if label]
    return 'attrfilter(labels, hirsel_fault_laws, deps(set({})))'.format(" ".join(targets))

def _core_image_impl(ctx):
    sources = ctx.actions.symlinked_dir("sources", {f.short_path: f for f in ctx.attrs.srcs})
    image = ctx.actions.declare_output("core-image", dir = True)
    ctx.actions.run(
        cmd_args(ctx.attrs.compiler[RunInfo], "image", "--libraries",
                 cmd_args(sources, format = "{}/core"), "--store", image.as_output(), "--json"),
        env = _product_env(ctx),
        category = "core_image",
    )
    return [DefaultInfo(default_output = image)]

_core_image = rule(
    impl = _core_image_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "compiler": attrs.exec_dep(providers = [RunInfo]),
        "srcs": attrs.list(attrs.source()),
        # Producing a checked library is an explicit integration gate.
        "labels": attrs.list(attrs.string(), default = ["gate"]),
    },
)

def hirsel_core_image(name, **kwargs):
    compiler = name + "-compiler"
    native.configured_alias(name = compiler, actual = "//:hirsel-cli-bin-hirsel", platform = "root//tools/buck2:checked")
    _product_rule(_core_image, "precheck", name = name, compiler = ":" + compiler,
                  visibility = ["PUBLIC"], **kwargs)

def _program_sources(ctx, name, sources):
    # Keep the library root's layout for helpers built from a source workspace.
    return ctx.actions.symlinked_dir(name, {
        src.short_path.removeprefix("core/"): src
        for src in sources
    })

# archives: the archive of a toolchain package and of each toolchain package
# it binds, directly or through another, by archive name.
ToolchainPackageInfo = provider(fields = ["archives"])

def _package_archives(packages):
    archives = {}
    for dep in packages:
        archives.update(dep[ToolchainPackageInfo].archives)
    return archives

_COMPILER_TOOLCHAIN_SOURCES = {"source": "compiler/hirsel-source/", "hcompiler": "compiler/hirsel-compiler/", "workspace_analysis": "compiler/hirsel-workspace-analysis/"}

def _toolchain_source_dest(package, short_path):
    prefix = _COMPILER_TOOLCHAIN_SOURCES.get(package)
    if prefix != None and short_path.startswith(prefix):
        return "programs/{}/{}".format(package, short_path.removeprefix(prefix))
    return short_path.removeprefix("core/")

def _toolchain_package_impl(ctx):
    # One toolchain package other than std, packed alone from
    # core/programs/<package> as <package>-<major>.hpkg by
    # tools/toolchain-dist/toolchain_programs.py. Its toolchain dependencies
    # come in as their own actions' archives, so each package is its own
    # cached remote action and independent packages pack in parallel.
    sources = ctx.actions.symlinked_dir("library-sources", {
        _toolchain_source_dest(ctx.attrs.package, src.short_path): src
        for src in ctx.attrs.sources
    })
    archive = ctx.actions.declare_output(ctx.attrs.archive)
    installed = _package_archives(ctx.attrs.deps)
    ctx.actions.run(
        # e: a driver's closed example client under its package directory, which
        # binds its Open client for the stage and pack checks and ships nowhere.
        cmd_args("/bin/sh", "-c", SCRATCH_SH + 'p=$1 c=$2 s=$3 o=$4 n=$5 e=$6; shift 6; exec python3 "$p" pack "$c" "$s" "$(dirname "$o")" "$scratch" "$n" ${e:+--closed-example "$n=$s/$n/$e"} -- "$@"', "sh",
                 ctx.attrs._programs, ctx.attrs.hirsel[DefaultInfo].default_outputs[0],
                 cmd_args(sources, format = "{}/programs"), archive.as_output(), ctx.attrs.package,
                 ctx.attrs.closed_example or "",
                 [installed[name] for name in sorted(installed)],
                 hidden = [ctx.attrs._hcfg, ctx.attrs._config_exporter] + ctx.attrs._hcfg_lib + ctx.attrs.llvm_libraries[DefaultInfo].default_outputs),
        env = {"HIRSEL_MEMORY_LIMIT": PRODUCT_MEMORY_LIMIT, "HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1",
               "HIRSEL_CONFIG_EXPORTER": cmd_args(ctx.attrs._config_exporter)},
        category = "toolchain_packages",
        identifier = ctx.attrs.package,
    )
    installed[ctx.attrs.archive] = archive
    return [DefaultInfo(default_output = archive), ToolchainPackageInfo(archives = installed)]

_toolchain_package = rule(
    impl = _toolchain_package_impl,
    attrs = {
        "hirsel": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "package": attrs.string(),
        "archive": attrs.string(),
        "closed_example": attrs.option(attrs.string(), default = None),
        "deps": attrs.list(attrs.dep(providers = [ToolchainPackageInfo])),
        "sources": attrs.list(attrs.source()),
        "llvm_libraries": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "_config_exporter": attrs.source(default = "root//:config-exporter"),
        "_hcfg": attrs.source(default = "root//tools/toolchain-dist:hcfg.py"),
        "_hcfg_lib": attrs.list(attrs.source(), default = _HCFG_LIB),
        "_programs": attrs.source(default = "root//tools/toolchain-dist:toolchain_programs.py"),
    },
)

def hirsel_toolchain_package(name, hirsel, package, archive, deps, closed_example = None):
    sources = native.glob(["core/core/**/*.hirsel", "core/std/**/*.hirsel", "core/std/hirsel.hcfg"], exclude = ["core/std/tests/**"])
    compiler_prefix = _COMPILER_TOOLCHAIN_SOURCES.get(package)
    if compiler_prefix != None:
        exclude = ["{}tests/**".format(compiler_prefix)] + (["{}main.hirsel".format(compiler_prefix), "{}guest_*.hirsel".format(compiler_prefix), "{}prepared_app*.hirsel".format(compiler_prefix)] if package == "hcompiler" else [])
        sources += native.glob(["{}*.hirsel".format(compiler_prefix)], exclude = exclude) + ["core/programs/{}/hirsel.hcfg".format(package)]
    else:
        sources += native.glob(["core/programs/{}/**/*.hirsel".format(package)]) + ["core/programs/{}/hirsel.hcfg".format(package)]
    if closed_example:
        sources.append("core/programs/{}/{}/hirsel.hcfg".format(package, closed_example))
    _toolchain_package(name = name, hirsel = _arm_cross_dep(hirsel),
                       llvm_libraries = _arm_cross_dep("toolchains//:llvm-libraries"),
                       package = package, archive = archive, deps = deps, sources = sources,
                       closed_example = closed_example)

def _toolchain_packages_impl(ctx):
    # The archives of the listed toolchain packages and of everything they
    # bind, as one directory of <name>-<major>.hpkg; links only, no action.
    archives = _package_archives(ctx.attrs.packages)
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir("packages", archives))]

hirsel_toolchain_packages = rule(
    impl = _toolchain_packages_impl,
    attrs = {"packages": attrs.list(attrs.dep(providers = [ToolchainPackageInfo]))},
)

def _repro_install_impl(ctx):
    _check_release_inputs(ctx)
    install = ctx.actions.declare_output("install", dir = True)
    archives = _package_archives(ctx.attrs.packages)
    # Publishing std with a runtime also lowers release std. Attach the
    # runtime to core instead and let requests check package images lazily.
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", "set -eu; " + SCRATCH_SH +
                 'export TMPDIR="$scratch/tmp"; mkdir -p "$TMPDIR" "$1"; root="$(cd "$1" && pwd)"; ' +
                 '"$2" core-product --install "$root" --runtime "$3" --link-kit "$4" >/dev/null; ' +
                 '"$2" std-product --install "$root" >/dev/null; shift 4; ' +
                 'for archive in "$@"; do cp "$archive" "$root/core-packages/"; done', "sh",
                 install.as_output(), ctx.attrs.hirsel[DefaultInfo].default_outputs[0],
                 ctx.attrs.runtime[DefaultInfo].sub_targets[runtime_target_key(BUCK_HOST)][DefaultInfo].default_outputs[0],
                 ctx.attrs.link_kit[DefaultInfo].default_outputs[0],
                 [archives[name] for name in sorted(archives)],
                 hidden = ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
        env = _product_env(ctx),
        category = "repro_install",
    )
    return [DefaultInfo(default_output = install), RunInfo(args = cmd_args(install, format = "{}/hirsel"))]

_repro_install = rule(
    impl = _repro_install_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "hirsel": attrs.dep(),
        "runtime": attrs.dep(),
        "link_kit": attrs.dep(),
        "packages": attrs.list(attrs.dep(providers = [ToolchainPackageInfo])),
        "fault_inputs": attrs.query(),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
    },
)

def hirsel_repro_install(name, hirsel, runtime, packages):
    kit = "root//tools/buck2/native-toolchain:kit"
    _product_rule(_repro_install, "toolchain_base", name = name, hirsel = hirsel, runtime = runtime,
                  link_kit = kit, packages = packages, fault_inputs = _fault_inputs([hirsel, runtime, kit] + packages),
                  visibility = ["PUBLIC"])

def _dev_fixture_cache_impl(ctx):
    libraries = ctx.actions.symlinked_dir("libraries", {
        src.short_path.removeprefix("core/"): src
        for src in ctx.attrs.libraries
    })
    files = {src.basename: src for src in ctx.attrs.testdata}
    base = ctx.actions.symlinked_dir("testdata", {name: src for name, src in files.items() if not name.startswith("dev_diff")})
    if ctx.attrs.dedicated:
        stages = [("fault-{}".format(r), base, str(r), ["fault"]) for r in range(5)]
    else:
        diff = ctx.actions.symlinked_dir("diff-testdata", files)
        stages = [
            ("release-0", base, "0", ["executable"]),
            ("module-0", base, "0", ["module"]),
        ] + [
            ("release-{}".format(r), base, str(r), ["executable", "module"])
            for r in range(1, 4)
        ] + [
            ("llvm-2", base, "2", ["llvm"]),
            # UdpBind selects an executable before dev publishes a module.
            ("diff", diff, "diff", ["module", "dedicated"]),
            ("watch", diff, "watch", ["module", "dedicated"]),
        ]

    # Each action extends a private copy of the preceding code store and XDG
    # cache, whose hirsel/store is the compiler store dev builds against. The
    # state directory holds the key for all of their packs.
    cache = None
    for index, (name, testdata, source, builds) in enumerate(stages):
        previous = [cache] if cache != None else []
        cache = ctx.actions.declare_output("cache" if index == len(stages) - 1 else "cache-" + name, dir = True)
        ctx.actions.run(
            cmd_args("/bin/sh", ctx.attrs._seed, ctx.attrs.install[DefaultInfo].default_outputs[0],
                     libraries, testdata, ctx.attrs.runtime[DefaultInfo].default_outputs[0],
                     cache.as_output(), ctx.attrs._llvm[DefaultInfo].default_outputs[0],
                     source, previous, "--", builds,
                     hidden = ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
            env = _product_env(ctx),
            category = "dev_fixture_cache",
            identifier = name,
        )
    return [DefaultInfo(default_output = cache)]

_dev_fixture_cache = rule(
    impl = _dev_fixture_cache_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "install": attrs.dep(),
        "runtime": attrs.dep(),
        "dedicated": attrs.bool(default = False),
        "libraries": attrs.list(attrs.source()),
        "testdata": attrs.list(attrs.source()),
        "_seed": attrs.source(default = "root//tools/buck2:dev_fixture_seed.sh"),
        "_llvm": attrs.dep(default = "root//tools/buck2/native-toolchain:llvm"),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
    },
)

def hirsel_dev_fixture_cache(name, install, runtime, dedicated = False):
    libraries = native.glob(["core/core/**", "core/std/**"])
    for package in ["claim_rule", "runner", "store"]:
        libraries += native.glob(["core/programs/{}/*.hirsel".format(package)]) + ["core/programs/{}/hirsel.hcfg".format(package)]
    libraries += native.glob(["core/programs/runner/tests/*.hirsel", "core/programs/runner/fixtures/**/*.hirsel", "core/programs/runner/refusals/*.hirsel", "core/programs/store/refusals/*.hirsel"])
    libraries += native.glob(["core/programs/runner/observe/*.hirsel"])
    testdata = ["crates/hirsel-cli/src/testdata/" + file for file in ["dev_diff_entries.hirsel", "dev_diff_fixture.sh", "dev_fixture.sh", "dev_place.hirsel"]]
    _product_rule(_dev_fixture_cache, "dev_fixture_cache", name = name, install = install, runtime = runtime,
                  dedicated = dedicated, libraries = libraries, testdata = testdata, visibility = ["PUBLIC"])

def _source_tool_impl(ctx):
    files = {f.short_path: f for f in ctx.attrs.srcs}
    if ctx.attrs.members:
        files["compiler/hirsel.hcfg"] = ctx.actions.write("hirsel.hcfg", "pkg_v1.Workspace(\n    members: [\n" +
            "".join(['        "{}",\n'.format(m) for m in ctx.attrs.members]) + "    ],\n)\n")
    sources = ctx.actions.copied_dir("sources", files)
    worker = ctx.actions.declare_output(ctx.attrs.program)
    runtime = ctx.attrs.runtime[DefaultInfo].default_outputs[0]
    cross = []
    if ctx.attrs.arm:
        cross = [cmd_args(ctx.attrs.arm[DefaultInfo].default_outputs[0], format = "{}/bin/aarch64-none-linux-gnu-gcc")]
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", 'set -eu; ' + SCRATCH_SH +
                 'export LLVM_SYS_231_PREFIX="$(cd "$1" && pwd)" TMPDIR="$scratch/tmp"; mkdir -p "$TMPDIR"; ' +
                 'hirsel="$(pwd)/$2" runtime="$(pwd)/$3" out="$(pwd)/$4"; src="$5"; shift 5; ' +
                 'if [ "$#" -gt 0 ]; then export PATH="$LLVM_SYS_231_PREFIX/bin:$PATH"; set -- --backend llvm --target aarch64-unknown-linux-gnu --cc "$(pwd)/$1"; fi; cd "$src"; ' +
                 'exec "$hirsel" build compiler/{} --no-debug-bundle --runtime "$runtime" "$@" '.format(ctx.attrs.program) +
                 '--libraries "$(pwd)/core" --store "$scratch/store" -o "$out" > /dev/null', "sh",
                 ctx.attrs._llvm[DefaultInfo].default_outputs[0],
                 ctx.attrs.hirsel[DefaultInfo].default_outputs[0],
                 runtime, worker.as_output(), sources, cross,
                 hidden = ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
        env = {"HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1"},
        category = "source_tool",
    )
    targets = {}
    if ctx.attrs.binder:
        target = "aarch64-unknown-linux-gnu" if ctx.attrs.arm else BUCK_HOST
        pin = ctx.actions.declare_output(ctx.attrs.program + "." + target + ".pin")
        ctx.actions.run(
            cmd_args("/bin/sh", "-c", 'set -eu; "$1" "$(wc -c < "$2")" < "$2" > "$3"', "sh",
                     ctx.attrs.binder[DefaultInfo].default_outputs[0], worker, pin.as_output()),
            category = "source_registration",
        )
        targets["pin"] = [DefaultInfo(default_output = pin)]
    return [DefaultInfo(default_output = worker, sub_targets = targets)]

_source_tool = rule(
    impl = _source_tool_impl,
    attrs = {
        "program": attrs.string(),
        "binder": attrs.option(attrs.dep(), default = None),
        "hirsel": attrs.dep(),
        "members": attrs.list(attrs.string()),
        "arm": attrs.option(attrs.dep(), default = None),
        "runtime": attrs.dep(),
        "srcs": attrs.list(attrs.source()),
        "_llvm": attrs.dep(default = "root//tools/buck2/native-toolchain:llvm"),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
    },
)

def _staged_source_tool_impl(ctx):
    worker = ctx.actions.copy_file(
        ctx.actions.declare_output(ctx.attrs.program),
        ctx.attrs.binary[DefaultInfo].default_outputs[0],
    )
    targets = {}
    if ctx.attrs.binder:
        pin = ctx.actions.declare_output(ctx.attrs.program + "." + BUCK_HOST + ".pin")
        ctx.actions.run(
            cmd_args("/bin/sh", "-c", 'set -eu; "$1" "$(wc -c < "$2")" < "$2" > "$3"', "sh",
                     ctx.attrs.binder[DefaultInfo].default_outputs[0], worker, pin.as_output()),
            category = "source_registration",
        )
        targets["pin"] = [DefaultInfo(default_output = pin)]
    return [DefaultInfo(default_output = worker, sub_targets = targets)]

_staged_source_tool = rule(
    impl = _staged_source_tool_impl,
    attrs = {
        "program": attrs.string(),
        "binary": attrs.dep(),
        "binder": attrs.option(attrs.dep(), default = None),
    },
)

def hirsel_read_source_worker(name, hirsel, base_runtime, **kwargs):
    members = ["hirsel-read-source", "hirsel-source"]
    srcs = native.glob(["core/core/**", "core/std/**"] + ["compiler/{}/**".format(m) for m in members])
    if BUCK_HOST == "x86_64-unknown-linux-gnu" and not kwargs.get("arm"):
        _staged_source_tool(name = name, program = "hirsel-read-source",
                            binary = "toolchains//:hirsel-read-source", binder = ":hirsel-pin-source", **kwargs)
        _staged_source_tool(name = "hirsel-pin-source", program = "hirsel-pin-source",
                            binary = "toolchains//:hirsel-pin-source")
        _source_tool(name = name + "-dist", program = "hirsel-read-source", hirsel = hirsel, runtime = base_runtime,
                     members = members, binder = ":hirsel-pin-source-dist", srcs = srcs + ["compiler/hirsel.lock"], **kwargs)
        _source_tool(name = "hirsel-pin-source-dist", program = "hirsel-pin-source", hirsel = hirsel,
                     runtime = base_runtime, members = [],
                     srcs = native.glob(["core/core/**", "core/std/**", "compiler/hirsel-pin-source/**"]))
        return
    _source_tool(name = name, program = "hirsel-read-source", hirsel = hirsel, runtime = base_runtime,
                 members = members, binder = ":hirsel-pin-source", srcs = srcs + ["compiler/hirsel.lock"], **kwargs)
    if not kwargs.get("arm"):
        _source_tool(name = "hirsel-pin-source", program = "hirsel-pin-source", hirsel = hirsel,
                     runtime = base_runtime, members = [],
                     srcs = native.glob(["core/core/**", "core/std/**", "compiler/hirsel-pin-source/**"]))

def hirsel_plans_worker(name, hirsel, base_runtime, **kwargs):
    members = ["hirsel-plans", "hirsel-guest-eval", "hirsel-source"]
    srcs = native.glob(["core/core/**", "core/std/**"] + ["compiler/{}/**".format(m) for m in members]) + ["compiler/hirsel.lock"]
    if BUCK_HOST == "x86_64-unknown-linux-gnu" and not kwargs.get("arm"):
        _staged_source_tool(name = name, program = "hirsel-plans",
                            binary = "toolchains//:hirsel-plans", binder = ":hirsel-pin-source", **kwargs)
        _source_tool(name = name + "-dist", program = "hirsel-plans", hirsel = hirsel, runtime = base_runtime,
                     members = members, binder = ":hirsel-pin-source-dist", srcs = srcs, **kwargs)
        return
    _source_tool(name = name, program = "hirsel-plans", hirsel = hirsel, runtime = base_runtime,
                 members = members, binder = ":hirsel-pin-source", srcs = srcs, **kwargs)

_PLACE_ENV_SH = (
    'set -eu; ' + SCRATCH_SH +
    'export LLVM_SYS_231_PREFIX="$(cd "$1" && pwd)" TMPDIR="$scratch/tmp"; mkdir -p "$TMPDIR" "$2"; ' +
    'root="$(cd "$2" && pwd)"; shift 2; '
)

def _place_products_impl(ctx):
    products = ctx.actions.declare_output("products", dir = True)
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", _PLACE_ENV_SH +
                 'exec "$1" std-product --install "$root" --runtime "$2" --link-kit "$3" > /dev/null', "sh",
                 ctx.attrs._llvm[DefaultInfo].default_outputs[0], products.as_output(),
                 ctx.attrs.hirsel[DefaultInfo].default_outputs[0],
                 ctx.attrs.runtime[DefaultInfo].default_outputs[0],
                 ctx.attrs._link_kit[DefaultInfo].default_outputs[0],
                 hidden = ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
        env = _product_env(ctx),
        category = "place_test_install",
    )
    return [DefaultInfo(default_output = products)]

_PLACE_PRODUCT_ATTRS = {
    "product_jobs": attrs.int(),
    "hirsel": attrs.dep(),
    "_llvm": attrs.dep(default = "root//tools/buck2/native-toolchain:llvm"),
    "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
}

_place_products = rule(
    impl = _place_products_impl,
    attrs = _PLACE_PRODUCT_ATTRS | {
        "runtime": attrs.dep(),
        "_link_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
    },
)

PlaceImagesInfo = provider(fields = ["prefix", "objects"])

def _place_prefix(ctx, name, prefix, objects, extras = None):
    # One RE Tree for all prepared objects exceeds the cache's 10 MiB decode
    # limit. Buck merges the individual trees without another upload.
    return ctx.actions.copied_dir(name, {"": prefix} | {
        "core-packages/prepared/objects/" + family: directory
        for family, directory in objects.items()
    } | (extras or {}))

def _place_images_impl(ctx):
    prefix = ctx.actions.declare_output("prefix", dir = True)
    objects = {family: ctx.actions.declare_output(family, dir = True) for family in ["annexes", "bodies", "groups"]}
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", _PLACE_ENV_SH +
                 'cp -RPp "$2/." "$root/"; chmod -R u+w "$root"; ' +
                 'cp "$3"/*.hpkg "$root/core-packages/"; "$1" toolchain-images "$root"; shift 3; ' +
                 'for dest do mv "$root/core-packages/prepared/objects/${dest##*/}" "$dest"; done', "sh",
                 ctx.attrs._llvm[DefaultInfo].default_outputs[0], prefix.as_output(),
                 ctx.attrs.hirsel[DefaultInfo].default_outputs[0],
                 ctx.attrs.products[DefaultInfo].default_outputs[0],
                 ctx.attrs.packages[DefaultInfo].default_outputs[0],
                 [directory.as_output() for directory in objects.values()],
                 hidden = ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
        env = _product_env(ctx),
        category = "place_images",
    )
    return [DefaultInfo(default_output = _place_prefix(ctx, "imaged", prefix, objects)),
            PlaceImagesInfo(prefix = prefix, objects = objects)]

_place_images = rule(
    impl = _place_images_impl,
    attrs = _PLACE_PRODUCT_ATTRS | {"products": attrs.dep(), "packages": attrs.dep()},
)

def _place_test_install_impl(ctx):
    images = ctx.attrs.images[PlaceImagesInfo]
    prefix = ctx.actions.declare_output("prefix", dir = True)
    helpers = ["pack_host", ctx.attrs.pack_host[DefaultInfo].default_outputs[0]]
    for name, dep in ctx.attrs.helpers.items():
        helpers.extend([name, cmd_args(dep[DefaultInfo].default_outputs[0], format = "{}/" + name)])
    ctx.actions.run(
        cmd_args("/bin/sh", "-c",
                 'set -eu; root="$2"; mkdir -p "$root"; cp -RPp "$1/." "$root/"; shift 2; ' +
                 'chmod u+w "$root"; bin="$root/libexec/hirsel"; mkdir -p "$bin"; chmod u+w "$bin"; ' +
                 'while [ "$#" -gt 0 ]; do ' +
                 'if ! [ -f "$2" ] || ! [ -x "$2" ]; then echo "missing executable: $1" >&2; exit 1; fi; ' +
                 'cp "$2" "$bin/$1"; shift 2; done', "sh",
                 images.prefix, prefix.as_output(), helpers),
        category = "place_assemble",
    )
    extras = {}
    if ctx.attrs.native_cli:
        native_cli = ctx.attrs.native_cli[DefaultInfo].default_outputs[0]
        extras["libexec/hirsel/hirsel-native"] = native_cli.project("hirsel-native")
        extras["libexec/hirsel/toolchain"] = native_cli.project("toolchain")
    install = _place_prefix(ctx, "install", prefix, images.objects, extras)
    views = {}
    if "platform_main" in ctx.attrs.helpers:
        views["platform-host"] = [DefaultInfo(default_output = install.project("libexec/hirsel"))]
    return [DefaultInfo(default_output = install, sub_targets = views),
            RunInfo(args = cmd_args(install, format = "{}/hirsel"))]

_place_test_install = rule(
    impl = _place_test_install_impl,
    attrs = {
        "images": attrs.dep(providers = [PlaceImagesInfo]),
        "pack_host": attrs.dep(),
        "helpers": attrs.dict(attrs.string(), attrs.dep()),
        "native_cli": attrs.option(attrs.dep(), default = None),
    },
)

def hirsel_place_test_install(name, hirsel, runtime, packages, pack_host, installs):
    products = name + "-products"
    images = name + "-images"
    native_cli = "toolchains//:hirsel-native" if BUCK_HOST == "x86_64-unknown-linux-gnu" else None
    _product_rule(_place_products, "place_test_install", name = products, hirsel = hirsel, runtime = runtime)
    _product_rule(_place_images, "toolchain_images", name = images, hirsel = hirsel,
                  products = ":" + products, packages = packages)
    for target, helpers in installs.items():
        _place_test_install(name = target, images = ":" + images, pack_host = pack_host,
                            helpers = {h: "//:toolchain-helpers[" + h + "]" for h in helpers},
                            native_cli = native_cli,
                            visibility = ["PUBLIC"])

def _darwin_foreign_kit_impl(ctx):
    output = ctx.actions.declare_output("darwin-foreign", dir = True)
    sources = ctx.actions.symlinked_dir("foreign-sources", {src.basename: src for src in ctx.attrs.sources})
    ctx.actions.run(
        cmd_args("python3", ctx.attrs._install, output.as_output(), ctx.attrs._link_kit[DefaultInfo].default_outputs[0],
                 ctx.attrs.llvm_lock, sources, APPLE_TARGETS["macos"]["triple"]),
        category = "darwin_foreign_kit",
    )
    return [DefaultInfo(default_output = output)]

hirsel_darwin_foreign_kit = rule(
    impl = _darwin_foreign_kit_impl,
    attrs = {
        "llvm_lock": attrs.source(),
        "sources": attrs.list(attrs.source()),
        "_install": attrs.source(default = "root//tools/toolchain-dist:darwin_foreign.py"),
        "_link_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
    },
)

# An archive whose bytes are a function of the files it holds.
TAR_SH = "tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=u=rwX,go=rX "

def _dist_compiler(ctx):
    if DIST_BOLT == "use":
        # Keep the build-tree RPATH valid. Install products with the final
        # compiler because BOLT changes its GNU build ID.
        return ctx.actions.copy_file("hirsel", ctx.attrs._bolt_compiler, executable_bit_override = True)
    return ctx.attrs.hirsel[DefaultInfo].default_outputs[0]

DIST_COMPILER_ATTRS = {"_bolt_compiler": attrs.source(default = "root//tools/toolchain-dist:hirsel-bolt")} if DIST_BOLT == "use" else {}

def _std_release_impl(ctx):
    # Speed and size executable std products share a store with the packed-module side.
    # The release std of the compiler's std image is lowered for one target per
    # action: <image>/release-std as an archive the bundle unpacks into its
    # core-packages, where `std-product --install` finds the side whole and
    # lowers none of it. The side is a function of the compiler and the target
    # alone, so every bundle of one compiler shares these actions.
    triple = ctx.attrs.triple
    archive = ctx.actions.declare_output("std-release/{}.tar".format(triple))
    consumer = ctx.attrs.consumer_llvm
    identity = ["--consumer-llvm", consumer[DefaultInfo].default_outputs[0]] if consumer else []
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", "set -eu; " + SCRATCH_SH +
                 'export TMPDIR="$scratch/tmp"; mkdir -p "$TMPDIR"; ' +
                 'compiler="$1"; target="$2"; archive="$3"; shift 3; ' +
                 '"$compiler" std-product --store "$scratch/store" --target "$target" "$@" > /dev/null; ' +
                 TAR_SH + '-C "$scratch/store" -cf "$archive" ' +
                 '$(cd "$scratch/store" && echo */release-std)', "sh",
                 _dist_compiler(ctx), triple, archive.as_output(), identity,
                 hidden = ctx.attrs.llvm_libraries[DefaultInfo].default_outputs),
        env = _product_env(ctx),
        category = "std_release_prebuild",
        identifier = triple,
    )
    return [DefaultInfo(default_output = archive)]

_std_release = rule(
    impl = _std_release_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "hirsel": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "triple": attrs.string(),
        "llvm_libraries": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "consumer_llvm": attrs.option(attrs.dep(), default = None),
    } | DIST_COMPILER_ATTRS,
)

def hirsel_std_release(hirsel, **kwargs):
    # Generate both target stds with x86_64 tools, using the shipped
    # compiler's LLVM file when naming the ARM64 bundle's packs.
    _product_rule(_std_release, "std_release_prebuild", hirsel = _arm_cross_dep(hirsel),
                  llvm_libraries = _arm_cross_dep("toolchains//:llvm-libraries"),
                  consumer_llvm = _arm_cross_value("toolchains//:engine-llvm"), **kwargs)

def _toolchain_base_impl(ctx):
    _check_release_inputs(ctx)
    # The installation before its packages and helpers, as one archive: the
    # compiler as `hirsel` with RPATH $ORIGIN/lib, libLLVM and the libraries it
    # loads, ld.lld and the link kit, the runtime archive for each target, and the core and std
    # images, recorded in hirsel-core-toolchain.json. The compiler copies
    # itself (or, when cross-assembling ARM64 on x86_64, the target compiler)
    # in; a request from the installation loads nothing outside it. It reads no
    # toolchain package, so it is built beside them.
    base = ctx.actions.declare_output("base.tar")
    runtime_targets = ctx.attrs.std_release.keys()
    embed_targets = EMBED_RUNTIME_TARGETS.keys() if ctx.attrs.embed_runtime else []
    foreign_kit = ctx.attrs.foreign_kit[DefaultInfo].default_outputs if ctx.attrs.foreign_kit else []
    compute_kit = ctx.attrs.compute_kit[DefaultInfo].default_outputs if ctx.attrs.compute_kit else []
    cross = ctx.attrs.host_hirsel != None
    runner = ctx.attrs.host_hirsel[DefaultInfo].default_outputs[0] if cross else _dist_compiler(ctx)
    shipped = [_dist_compiler(ctx)] if cross else []
    consumer_llvm = [ctx.attrs.consumer_llvm[DefaultInfo].default_outputs[0]] if ctx.attrs.consumer_llvm else []
    consumer_compiler_arg = ' --consumer-compiler "$shipped"' if cross else ''
    consumer_llvm_arg = ' --consumer-llvm "$consumer_llvm"' if consumer_llvm else ''
    script = ctx.actions.write("install.sh", [
        "set -eu",
        SCRATCH_SH,
        'compiler="$1"; base="$2"; kit="$3"; shift 3',
    ] + (['shipped="$1"; shift'] if cross else []) + (['consumer_llvm="$1"; shift'] if consumer_llvm else []) + [
        'root="$scratch/root"; export TMPDIR="$scratch/tmp"; mkdir -p "$root" "$TMPDIR"',
        '"$compiler" core-product --install "$root"' + consumer_compiler_arg + ' > /dev/null',
    ] + (['cp -R "$1" "$root/compute"; shift'] if compute_kit else []) + ([
        'foreign="$1"; shift',
        'mkdir -p "$root/libexec/hirsel"',
        'cp -R "$foreign" "$root/libexec/hirsel/darwin-foreign"',
    ] if foreign_kit else []) + [
        # Each target's release std, prebuilt by its own action.
        'tar -m -C "$root/core-packages" -xf "$1"; shift'
        for _ in runtime_targets
    ] + [
        '"$compiler" std-product --install "$root"' + consumer_compiler_arg + consumer_llvm_arg + ' --link-kit "$kit" --target "$1" ' +
        " ".join(['--{} "${{{}}}"'.format(slot, i + 2) for i, slot in enumerate(ctx.attrs.runtimes)]) +
        (' --exec-helper "${{{}}}"'.format(len(ctx.attrs.runtimes) + 2) if triple in EXEC_HELPER_TARGETS else '') +
        ' > /dev/null; shift {}'.format(len(ctx.attrs.runtimes) + (2 if triple in EXEC_HELPER_TARGETS else 1))
        for triple in runtime_targets
    ] + [
        '"$compiler" std-product --install "$root"' + consumer_compiler_arg + consumer_llvm_arg + ' --link-kit "$kit" --target "$1" --embed-runtime "$2" > /dev/null; shift 2'
        for _ in embed_targets
    ] + [
        TAR_SH + '-C "$root" -cf "$base" .',
    ])
    runtimes = []
    for triple in runtime_targets:
        runtimes.append(triple)
        for dep in ctx.attrs.runtimes.values():
            runtimes.append(dep[DefaultInfo].sub_targets[runtime_target_key(triple)][DefaultInfo].default_outputs[0])
        if triple in EXEC_HELPER_TARGETS:
            runtimes.append(ctx.attrs.exec_helpers[DefaultInfo].sub_targets[triple][DefaultInfo].default_outputs[0])
    for triple in embed_targets:
        runtimes.append(triple)
        runtimes.append(ctx.attrs.embed_runtime[DefaultInfo].sub_targets[runtime_target_key(triple)][DefaultInfo].default_outputs[0])
    std_release = [dep[DefaultInfo].default_outputs[0] for dep in ctx.attrs.std_release.values()]
    hidden = list(ctx.attrs._llvm_libraries[DefaultInfo].default_outputs)
    if ctx.attrs.host_llvm_libraries:
        hidden.extend(ctx.attrs.host_llvm_libraries[DefaultInfo].default_outputs)
    ctx.actions.run(
        cmd_args("/bin/sh", script, runner, base.as_output(),
                 ctx.attrs.link_kit[DefaultInfo].default_outputs[0], shipped, consumer_llvm,
                 compute_kit, foreign_kit, std_release, runtimes,
                 hidden = hidden),
        env = _product_env(ctx),
        category = "toolchain_base",
    )
    return [DefaultInfo(default_output = base)]

_toolchain_base = rule(
    impl = _toolchain_base_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "hirsel": attrs.dep(),
        "host_hirsel": attrs.option(attrs.configured_dep(), default = None),
        "host_llvm_libraries": attrs.option(attrs.configured_dep(), default = None),
        "consumer_llvm": attrs.option(attrs.dep(), default = None),
        "runtimes": attrs.dict(attrs.string(), attrs.dep(), sorted = False),
        "embed_runtime": attrs.option(attrs.dep(), default = None),
        "exec_helpers": attrs.dep(),
        "foreign_kit": attrs.option(attrs.dep(), default = None),
        "std_release": attrs.dict(attrs.string(), attrs.dep(), sorted = False),
        "link_kit": attrs.dep(),
        "compute_kit": attrs.option(attrs.dep(), default = None),
        "fault_inputs": attrs.query(),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
    } | DIST_COMPILER_ATTRS,
)

def hirsel_toolchain_base(fault_test = False, **kwargs):
    if fault_test:
        if read_root_config("hirsel", "fault_packaging_test", "false") != "true":
            return
    _product_rule(
        _toolchain_base,
        "toolchain_base",
        host_hirsel = _arm_cross_option(kwargs["hirsel"]),
        host_llvm_libraries = _arm_cross_option("toolchains//:llvm-libraries"),
        consumer_llvm = _arm_cross_value("toolchains//:engine-llvm"),
        link_kit = DIST_LINK_KIT,
        fault_inputs = _fault_inputs([kwargs.get(name) for name in ["hirsel", "exec_helpers", "embed_runtime", "foreign_kit", "compute_kit"]] +
                                     kwargs["runtimes"].values() + kwargs["std_release"].values() +
                                     ["root//tools/buck2/native-toolchain:kit"]),
        **kwargs
    )

# Unpack a base installation at $root and add the toolchain packages.
INSTALLED_SH = 'mkdir -p "$root"; tar -m -C "$root" -xf "$base"; cp "$packages"/*.hpkg "$root/core-packages/"'

def _toolchain_helpers_impl(ctx):
    # Host programs named in product.hcfg, each built by the installed host compiler into
    # <helper>/<helper> + debug file. Buck2 only empties an action's scratch before rerunning
    # it, so each action deletes its own (~2 GB unpacked base + cache) after building.
    platform_sources = _program_sources(ctx, "platform-sources", ctx.attrs.platform_sources)
    explain_sources = ctx.actions.symlinked_dir("explain-sources", {s.short_path: s for s in ctx.attrs.explain_sources}) if ctx.attrs.explain_sources else None
    target = [ctx.attrs.target] if ctx.attrs.target else []
    views = {}
    for helper, embedded in BUILT_HELPERS.items():
        # The embedded platform host has no separate debug file in the bundle.
        install = ["--install-elf"] if ctx.attrs.distribution and not embedded else []
        output = ctx.actions.declare_output("helpers/" + helper, dir = True)
        helper_sources = cmd_args(explain_sources, format = "{}/core/programs/platform") if helper == "explain" and explain_sources else cmd_args(platform_sources, format = "{}/programs/platform")
        ctx.actions.run(
            cmd_args("/bin/sh", "-c", "set -eu; " + SCRATCH_SH +
                     'base="$1"; packages="$2"; root="$scratch/root"; export TMPDIR="$scratch/tmp"; mkdir -p "$TMPDIR"; ' +
                     INSTALLED_SH + '; programs="$3"; product="$4"; sources="$5"; name="$6"; out="$7"; shift 7; ' +
                     'python3 "$programs" helper "$product" "$root" "$sources" "$TMPDIR" "$name" "$out" "$@"; ' +
                     'rm -rf "$scratch"', "sh",
                     ctx.attrs.base[DefaultInfo].default_outputs[0],
                     ctx.attrs.toolchain_packages[DefaultInfo].default_outputs[0],
                     ctx.attrs._programs, ctx.attrs._product, helper_sources, helper, output.as_output(), install, target,
                     hidden = [ctx.attrs._hcfg, ctx.attrs._config_exporter] + ctx.attrs._hcfg_lib),
            env = _product_env(ctx) | {"HIRSEL_CONFIG_EXPORTER": cmd_args(ctx.attrs._config_exporter)},
            category = "toolchain_helper",
            identifier = helper,
        )
        views[helper] = [DefaultInfo(default_output = output)]
    return [DefaultInfo(default_outputs = [view[0].default_outputs[0] for view in views.values()], sub_targets = views)]

_toolchain_helpers = rule(
    impl = _toolchain_helpers_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "base": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "toolchain_packages": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "target": attrs.option(attrs.string(), default = None),
        "platform_sources": attrs.list(attrs.source()),
        "explain_sources": attrs.list(attrs.source(), default = []),
        "distribution": attrs.bool(),
        "_config_exporter": attrs.source(default = "root//:config-exporter"),
        "_product": attrs.source(default = "root//tools/toolchain-dist:product.hcfg"),
        "_hcfg": attrs.source(default = "root//tools/toolchain-dist:hcfg.py"),
        "_hcfg_lib": attrs.list(attrs.source(), default = _HCFG_LIB),
        "_programs": attrs.source(default = "root//tools/toolchain-dist:toolchain_programs.py"),
    },
)

def hirsel_toolchain_helpers(base, toolchain_packages, **kwargs):
    _product_rule(_toolchain_helpers, "toolchain_helper", base = _arm_cross_dep(base), toolchain_packages = _arm_cross_dep(toolchain_packages),
                  target = _arm_cross_value("aarch64-unknown-linux-gnu"), **kwargs)

def _toolchain_images_impl(ctx):
    _check_release_inputs(ctx)
    # Keep the entire updated installation together. Image production also
    # publishes target proofs, objects and their registration.
    images = ctx.actions.declare_output("imaged", dir = True)
    cross = ctx.attrs.host_hirsel != None
    host_hirsel = [ctx.attrs.host_hirsel[DefaultInfo].default_outputs[0]] if cross else []
    hidden = list(ctx.attrs.host_llvm_libraries[DefaultInfo].default_outputs) if ctx.attrs.host_llvm_libraries else []
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", "set -eu; " + SCRATCH_SH +
                 'base="$1"; mkdir -p "$2"; root="$(cd "$2" && pwd)"; packages="$3"; ' +
                 'export TMPDIR="$scratch/tmp"; mkdir -p "$TMPDIR"; ' +
                 INSTALLED_SH + '; exec ' + ('"$4"' if cross else '"$root/hirsel"') + ' toolchain-images "$root"', "sh",
                 ctx.attrs.base[DefaultInfo].default_outputs[0], images.as_output(),
                 ctx.attrs.toolchain_packages[DefaultInfo].default_outputs[0], host_hirsel,
                 hidden = hidden),
        env = _product_env(ctx),
        category = "toolchain_images",
    )
    return [DefaultInfo(default_output = images)]

_toolchain_images = rule(
    impl = _toolchain_images_impl,
    attrs = {
        "product_jobs": attrs.int(),
        "base": attrs.dep(),
        "host_hirsel": attrs.option(attrs.configured_dep(), default = None),
        "host_llvm_libraries": attrs.option(attrs.configured_dep(), default = None),
        "toolchain_packages": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "fault_inputs": attrs.query(),
    },
)

def hirsel_toolchain_images(name, base, toolchain_packages):
    _product_rule(
        _toolchain_images,
        "toolchain_images",
        name = name,
        base = base,
        host_hirsel = _arm_cross_option("//:hirsel-cli-bin-hirsel"),
        host_llvm_libraries = _arm_cross_option("toolchains//:llvm-libraries"),
        toolchain_packages = _arm_cross_dep(toolchain_packages),
        fault_inputs = _fault_inputs([base, toolchain_packages]),
    )

def _toolchain_bundle_impl(ctx):
    _check_release_inputs(ctx)
    images = ctx.attrs.images[DefaultInfo].default_outputs[0]
    bundle = ctx.actions.declare_output("hirsel-toolchain", dir = True)
    helpers = ctx.attrs.helpers[DefaultInfo].sub_targets
    embedded = [helpers[name][DefaultInfo].default_outputs[0] for name, embed in BUILT_HELPERS.items() if embed]
    if len(embedded) != 1:
        fail("product.hcfg must name one embedded helper")
    ctx.actions.run(
        cmd_args("/bin/sh", "-c",
                 'set -eu; root="$2"; mkdir -p "$root"; cp -RPp "$1/." "$root/"; ' +
                 'chmod u+w "$root" "$root/hirsel"; mkdir -p "$root/libexec/hirsel"; chmod u+w "$root/libexec/hirsel"; ' +
                 'objcopy="$3"; retain="$4"; prof="$5"; host="$6"; pack="$7"; reader="$8"; shift 8; pin="$1"; guest="$2"; plans="$3"; shift 3; ' +
                 'for helper in "$@"; do cp -R "$helper/." "$root/libexec/hirsel/"; done; ' +
                 'cp "$retain" "$root/libexec/hirsel/store_retain"; cp "$prof" "$root/libexec/hirsel/prof"; ' +
                 'cp "$pack" "$root/libexec/hirsel/pack_host"; cp "$reader" "$root/libexec/hirsel/hirsel-read-source"; cp "$pin" "$root/libexec/hirsel/"; cp -R "$guest/." "$root/libexec/hirsel/"; cp -R "$plans/." "$root/libexec/hirsel/"; ' +
                 '"$objcopy" --add-section ".hirsel_host=$host" "$root/hirsel"', "sh",
                 images, bundle.as_output(),
                 cmd_args(ctx.attrs._clang[DefaultInfo].default_outputs[0], format = "{}/bin/llvm-objcopy"),
                 ctx.attrs.retain_helper[DefaultInfo].default_outputs[0],
                 ctx.attrs.prof_helper[DefaultInfo].default_outputs[0],
                 cmd_args(embedded[0], format = "{}/" + [name for name, embed in BUILT_HELPERS.items() if embed][0]),
                 ctx.attrs.pack_host[DefaultInfo].default_outputs[0],
                 ctx.attrs.reader[DefaultInfo].default_outputs[0],
                 ctx.attrs.reader[DefaultInfo].sub_targets["pin"][DefaultInfo].default_outputs[0],
                 ctx.actions.copied_dir("guest", guest_files(ctx.attrs.guest, ctx.attrs.guest_target)),
                 ctx.actions.copied_dir("plans", plans_files(ctx.attrs.plans)),
                 [helpers[name][DefaultInfo].default_outputs[0] for name, embed in BUILT_HELPERS.items() if not embed]),
        env = {"HIRSEL_MEMORY_LIMIT": PRODUCT_MEMORY_LIMIT, "HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1"},
        category = "toolchain_bundle",
    )
    output = bundle
    if ctx.attrs.commit:
        stamped = ctx.actions.declare_output("hirsel-toolchain-stamped", dir = True)
        ctx.actions.run(
            cmd_args(
                "/bin/sh",
                "-c",
                'set -eu; mkdir -p "$2"; cp -RPp "$1/." "$2/"; chmod u+w "$2"; '
                + 'python3 -c \'import hashlib, json, pathlib, sys; '
                + 'root, commit = pathlib.Path(sys.argv[1]), sys.argv[2]; '
                + 'digest = hashlib.sha256((root / "hirsel").read_bytes()).hexdigest(); '
                + '(root / "hirsel-build.json").write_text(json.dumps({"version": "0.0.0-dev", "commit": commit, "hirsel_sha256": digest}) + "\\n")\' '
                + '"$2" "$3"',
                "sh",
                bundle,
                stamped.as_output(),
                ctx.attrs.commit,
            ),
            category = "toolchain_stamp",
        )
        output = stamped
    return [
        DefaultInfo(default_output = output),
        RunInfo(args = cmd_args(output, format = "{}/hirsel")),
    ]

_toolchain_bundle = rule(
    impl = _toolchain_bundle_impl,
    attrs = {
        "images": attrs.dep(),
        "commit": attrs.string(default = ""),
        "helpers": attrs.dep(),
        "pack_host": attrs.dep(),
        "reader": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "guest": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "guest_target": attrs.string(),
        "plans": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "retain_helper": attrs.dep(),
        "prof_helper": attrs.dep(),
        "_clang": attrs.dep(default = "toolchains//:clang"),
        "fault_inputs": attrs.query(),
    },
)

def hirsel_toolchain_bundle(name, base, toolchain_packages, **kwargs):
    images = name + "-package-images"
    hirsel_toolchain_images(images, base, toolchain_packages)
    helpers = [kwargs[key] for key in ["helpers", "pack_host", "retain_helper", "prof_helper"]]
    host_reader = "//:hirsel-read-source-dist" if name.endswith("-dist") and BUCK_HOST == "x86_64-unknown-linux-gnu" else "//:hirsel-read-source"
    host_plans = "//:hirsel-plans-dist" if name.endswith("-dist") and BUCK_HOST == "x86_64-unknown-linux-gnu" else "//:hirsel-plans"
    _toolchain_bundle(
        name = name,
        images = ":" + images,
        reader = _arm_cross_value(("//:hirsel-read-source-arm", ARM_DIST_BUILDER), host_reader),
        guest = _arm_cross_value(("//:hirsel-guest-check", ARM_DIST_BUILDER), "//:hirsel-guest-check"),
        guest_target = _arm_cross_value("aarch64-unknown-linux-gnu", BUCK_HOST),
        plans = _arm_cross_value(("//:hirsel-plans-arm", ARM_DIST_BUILDER), host_plans),
        fault_inputs = _arm_cross_value(_fault_inputs(helpers + ["//:hirsel-read-source-arm", "//:hirsel-plans-arm"]),
                                        _fault_inputs(helpers + [host_reader, host_plans])),
        commit = read_root_config("hirsel", "commit", "") if name == "hirsel-toolchain" else "",
        **kwargs
    )

def _store_retain_impl(ctx):
    runner = _bundle_runtime(ctx, ctx.attrs.receiver, "store-retain-main.a", "host")
    libraries = ctx.actions.symlinked_dir("retain-sources", {
        source.short_path.removeprefix("core/"): source
        for source in ctx.attrs.sources
    })
    output = ctx.actions.declare_output("store_retain")
    target = [ctx.attrs.target] if ctx.attrs.target else []
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", SCRATCH_SH + 'retain="$1"; compiler="$2"; product="$3"; libs="$4"; runner="$5"; kit="$6"; ar="$7"; out="$8"; shift 8; exec python3 "$retain" link "$compiler" "$product" "$libs" "$runner" "$kit" "$ar" "$scratch" "$out" "$@"', "sh",
                 ctx.attrs._retain, ctx.attrs.hirsel[DefaultInfo].default_outputs[0], ctx.attrs._product,
                 libraries, runner, ctx.attrs._kit[DefaultInfo].default_outputs[0],
                 cmd_args(ctx.attrs._llvm[DefaultInfo].default_outputs[0], format = "{}/bin/llvm-ar"),
                 output.as_output(), target,
                 hidden = [ctx.attrs._hcfg, ctx.attrs._config_exporter, ctx.attrs._link, ctx.attrs._programs] + ctx.attrs._hcfg_lib + ctx.attrs.llvm_libraries[DefaultInfo].default_outputs),
        env = {"HIRSEL_MEMORY_LIMIT": PRODUCT_MEMORY_LIMIT, "HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1",
               "HIRSEL_CONFIG_EXPORTER": cmd_args(ctx.attrs._config_exporter)},
        category = "store_retain_link",
    )
    return [DefaultInfo(default_output = output)]

_store_retain = rule(
    impl = _store_retain_impl,
    attrs = {
        "hirsel": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "receiver": attrs.dep(providers = [MergedLinkInfo, RustLinkInfo]),
        "sources": attrs.list(attrs.source()),
        "target": attrs.option(attrs.string(), default = None),
        "_config_exporter": attrs.source(default = "root//:config-exporter"),
        "_hcfg": attrs.source(default = "root//tools/toolchain-dist:hcfg.py"),
        "_hcfg_lib": attrs.list(attrs.source(), default = _HCFG_LIB),
        "_product": attrs.source(default = "root//tools/toolchain-dist:product.hcfg"),
        "_programs": attrs.source(default = "root//tools/toolchain-dist:toolchain_programs.py"),
        "_retain": attrs.source(default = "root//tools/toolchain-dist:store_retain.py"),
        "_kit": attrs.dep(default = "root//tools/buck2/native-toolchain:kit"),
        "_link": attrs.source(default = "root//tools/toolchain-dist:link_exec_helper.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
        "llvm_libraries": attrs.one_of(attrs.configured_dep(), attrs.dep()),
        "_parts": attrs.source(default = "//tools/buck2:runtime_parts.py"),
    },
)

def hirsel_store_retain(hirsel, **kwargs):
    _store_retain(hirsel = _arm_cross_dep(hirsel), llvm_libraries = _arm_cross_dep("toolchains//:llvm-libraries"),
                  target = _arm_cross_value("aarch64-unknown-linux-gnu"), **kwargs)
    _store_retain_darwin_program(
        name = kwargs["name"] + "-darwin-program",
        hirsel = hirsel,
        sources = kwargs["sources"],
        runtime = "//:hirsel-core-rt-archives[" + APPLE_TARGETS["macos"]["triple"] + "]",
        decode = "//:hirsel-data-decode-component[" + APPLE_TARGETS["macos"]["triple"] + "]",
    )

def _store_retain_darwin_program_impl(ctx):
    libraries = ctx.actions.symlinked_dir("retain-sources", {
        source.short_path.removeprefix("core/"): source
        for source in ctx.attrs.sources
    })
    llvm = ctx.attrs._llvm[DefaultInfo].default_outputs[0]
    output = ctx.actions.declare_output("store-retain-program.a")
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", SCRATCH_SH +
                 'retain="$1"; compiler="$2"; product="$3"; libs="$4"; llvm="$5"; parts="$6"; runtime="$7"; out="$8"; target="$9"; ' +
                 'python3 "$retain" adapter "$compiler" "$product" "$libs" "$llvm/bin/llvm-ar" "$scratch" "$scratch/store.a" "$target" && ' +
                 'exec python3 "$parts" --llvm "$llvm" --archive "$runtime" --native-archive "$scratch/store.a" --output "$out" --role program', "sh",
                 ctx.attrs._retain, ctx.attrs.hirsel[DefaultInfo].default_outputs[0], ctx.attrs._product,
                 libraries, llvm, ctx.attrs._parts, ctx.attrs.runtime[DefaultInfo].default_outputs[0],
                 output.as_output(), APPLE_TARGETS["macos"]["triple"],
                 hidden = [ctx.attrs._hcfg, ctx.attrs._config_exporter, ctx.attrs._programs] + ctx.attrs._hcfg_lib + ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
        env = {"HIRSEL_MEMORY_LIMIT": PRODUCT_MEMORY_LIMIT, "HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1",
               "HIRSEL_CONFIG_EXPORTER": cmd_args(ctx.attrs._config_exporter)},
        category = "store_retain_darwin_program",
    )
    # Keep the pair together even after realpath resolves a Buck output.
    directory = ctx.actions.copied_dir(
        "sealed",
        {
            output.basename: output,
            "libhirsel_data_decode_component.a": ctx.attrs.decode[DefaultInfo].default_outputs[0],
        },
    )
    return [DefaultInfo(default_output = directory.project(output.basename).with_associated_artifacts([directory]))]

_store_retain_darwin_program = rule(
    impl = _store_retain_darwin_program_impl,
    attrs = {
        "hirsel": attrs.dep(),
        "sources": attrs.list(attrs.source()),
        "runtime": attrs.dep(),
        "decode": attrs.dep(),
        "_config_exporter": attrs.source(default = "root//:config-exporter"),
        "_hcfg": attrs.source(default = "root//tools/toolchain-dist:hcfg.py"),
        "_hcfg_lib": attrs.list(attrs.source(), default = _HCFG_LIB),
        "_product": attrs.source(default = "root//tools/toolchain-dist:product.hcfg"),
        "_programs": attrs.source(default = "root//tools/toolchain-dist:toolchain_programs.py"),
        "_retain": attrs.source(default = "root//tools/toolchain-dist:store_retain.py"),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
        "_parts": attrs.source(default = "//tools/buck2:runtime_parts.py"),
    },
)
