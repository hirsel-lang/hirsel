"""Compiler-built source tools (reader, binder, plans and packed-place workers) and their registration pins."""

load("@root//tools/toolchain-dist:product.bzl", "BUCK_HOST")
load(":rust_rules.bzl", "SCRATCH_SH")

def _source_tool_impl(ctx):
    files = {f.short_path: f for f in ctx.attrs.srcs}
    if ctx.attrs.checker_only:
        manifest = ctx.actions.declare_output("compiler-checker.hcfg")
        ctx.actions.run(
            cmd_args("python3", "-c",
                     'import pathlib, re, sys; ' +
                     't = pathlib.Path(sys.argv[1]).read_text().split("\\n    tests:", 1)[0]; ' +
                     'keep = {"ir","types","check","patterns","intrinsic","pack_export","driver","closed","test_selection"}; ' +
                     'rows = [f\'        ("{f}", "{u}"),\\n\' for f, u in re.findall(r\'\\("([^"]+)",\\s*"([^"]+)"\\)\', t) ' +
                     'if u in keep or (u == "standalone" and f == "standalone_sha256.hirsel") or (u == "native" and f == "native_par.hirsel")]; ' +
                     'm = re.search(r"(    sources:\\s*\\[\\n).*?(\\n    \\],)", t, re.S); ' +
                     't = t[:m.start(1)] + m.group(1) + "".join(rows) + "    ]," + t[m.end(2):]; ' +
                     't = t.replace("    dependencies: [\\n", \'    dependencies: [\\n        ("std", Toolchain(package: "std", major: 1, authority: [])),\\n\', 1); ' +
                     'pathlib.Path(sys.argv[2]).write_text(t.rstrip() + "\\n)\\n")',
                     files["compiler/hirsel-compiler/hirsel.hcfg"], manifest.as_output()),
            category = "source_tool_manifest",
        )
        files["compiler/hirsel-compiler/hirsel.hcfg"] = manifest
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
        "checker_only": attrs.bool(default = False),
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

def hirsel_packed_place_worker(name, hirsel, base_runtime, **kwargs):
    members = ["hirsel-packed-place", "hirsel-compiler", "hirsel-code-admission", "hirsel-guest-eval",
               "hirsel-read-source", "hirsel-registry-check", "hirsel-source"]
    srcs = native.glob(["core/core/**", "core/std/**"] + ["compiler/{}/**".format(m) for m in members]) + ["compiler/hirsel.lock"]
    if BUCK_HOST == "x86_64-unknown-linux-gnu" and not kwargs.get("arm"):
        _staged_source_tool(name = name, program = "hirsel-packed-place",
                            binary = "toolchains//:hirsel-packed-place", binder = ":hirsel-pin-source", **kwargs)
        return
    _source_tool(name = name, program = "hirsel-packed-place", hirsel = hirsel, runtime = base_runtime,
                 members = members, binder = ":hirsel-pin-source", srcs = srcs, **kwargs)

def hirsel_os_worker(name, hirsel, base_runtime, **kwargs):
    members = ["hirsel-os-worker", "hirsel-compiler", "hirsel-read-source", "hirsel-guest-eval", "hirsel-format", "hirsel-source"]
    srcs = native.glob(["core/core/**", "core/std/**"] + ["compiler/{}/**".format(m) for m in members]) + ["compiler/hirsel.lock"]
    if BUCK_HOST == "x86_64-unknown-linux-gnu" and not kwargs.get("arm"):
        _source_tool(name = name, program = "hirsel-os-worker", checker_only = True, hirsel = hirsel, runtime = base_runtime,
                     members = members, binder = ":hirsel-pin-source", srcs = srcs, **kwargs)
        _source_tool(name = name + "-dist", program = "hirsel-os-worker", checker_only = True, hirsel = hirsel, runtime = base_runtime,
                     members = members, binder = ":hirsel-pin-source-dist", srcs = srcs, **kwargs)
        return
    _source_tool(name = name, program = "hirsel-os-worker", checker_only = True, hirsel = hirsel, runtime = base_runtime,
                 members = members, binder = ":hirsel-pin-source", srcs = srcs, **kwargs)
