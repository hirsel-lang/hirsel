"""Build, verify and pin the target-specific guest producers a toolchain installs."""

load("@root//tools/toolchain-dist:product.bzl", "BUCK_HOST")
load(":rust_rules.bzl", "SCRATCH_SH")

def _cross_driver(ctx, sources):
    driver = ctx.actions.declare_output("guest-builder")
    ctx.actions.run(
        cmd_args("/bin/sh", "-ec", SCRATCH_SH +
                 'cli="$PWD/$1"; out="$PWD/$2"; cd "$3"; ' +
                 'python3 -B tools/self-hosting/guest_install.py driver "$scratch/compiler"; ' +
                 'cd "$scratch"; "$cli" lock compiler/hirsel-compiler --offline; ' +
                 '"$cli" build compiler/hirsel-compiler --frozen -o builder; cp builder "$out"', "sh",
                 ctx.attrs.hirsel[RunInfo], driver.as_output(), sources),
        category = "guest_builder",
    )
    return driver

def _worker(ctx, sources, target, cross):
    worker, manifest, providers, captured, verified = [
        ctx.actions.declare_output(target + "/" + name)
        for name in ["hirsel-guest", "guest.manifest", "guest.providers", "built", "verified"]
    ]
    llvm = ctx.attrs._llvm[DefaultInfo].default_outputs[0]
    if cross:
        build = (
            'python3 -B tools/self-hosting/guest_install.py cross "$scratch/worker" "$cli" "$shell" "$bin"; '
        )
    else:
        build = (
            'cd "$scratch"; "$cli" build worker/hirsel-compiler --frozen --backend direct --target "$target" -o worker-bin; ' +
            'cp worker-bin "$bin"; '
        )
    ctx.actions.run(
        cmd_args("/bin/sh", "-ec", SCRATCH_SH +
                 'cli="$PWD/$1"; bin="$PWD/$2"; manifest="$PWD/$3"; providers="$PWD/$4"; ' +
                 'target="$5"; receipt="$PWD/$6"; hirsel="$PWD/$8"; shell="$PWD/${9:-}"; cd "$7"; ' +
                 'python3 -B tools/self-hosting/guest_install.py stage "$target" "$scratch/worker" "$manifest" "$providers" "$hirsel"; ' +
                 build +
                 'sha256sum "$bin" "$manifest" "$providers" > "$scratch/digests"; ' +
                 'echo "$target" > "$receipt"; cut -d" " -f1 "$scratch/digests" >> "$receipt"', "sh",
                 cross if cross else ctx.attrs.hirsel[RunInfo],
                 worker.as_output(), manifest.as_output(), providers.as_output(),
                 target, captured.as_output(), sources, ctx.attrs.hirsel[RunInfo],
                 [ctx.attrs.arm_shell[DefaultInfo].default_outputs[0]] if cross else []),
        env = {"HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1"},
        category = "guest_worker",
        identifier = target,
    )
    ctx.actions.run(
        cmd_args("python3", "-B", cmd_args(sources, format = "{}/tools/self-hosting/guest_install.py"),
                 "verify", target, cmd_args(llvm, format = "{}/bin/llvm-readobj"),
                 worker, manifest, providers, captured, verified.as_output()),
        category = "guest_verification",
        identifier = target,
    )
    pin = ctx.actions.declare_output(target + "/hirsel-guest." + target + ".pin")
    ctx.actions.run(
        cmd_args("python3", "-B", cmd_args(sources, format = "{}/tools/self-hosting/guest_install.py"),
                 "pin", target, worker, manifest, providers, pin.as_output(), hidden = verified),
        category = "guest_registration",
        identifier = target,
    )
    return {"hirsel-guest": worker, "guest.manifest": manifest, "guest.providers": providers,
            "pin": pin, "verified": verified}

def _guest_impl(ctx):
    files = {f.short_path: f for f in ctx.attrs.srcs}
    files.update({"tools/lib/" + f.basename: f for f in ctx.attrs.lib})
    sources = ctx.actions.copied_dir("guest-inputs", files)
    targets = {BUCK_HOST: None}
    if ctx.attrs.arm_shell:
        targets["aarch64-unknown-linux-gnu"] = _cross_driver(ctx, sources)
    outputs = {}
    checks = []
    for target, cross in targets.items():
        row = _worker(ctx, sources, target, cross)
        checks.append(row["pin"])
        for key, file in row.items():
            name = key if target == BUCK_HOST else target + "-" + key
            outputs[name] = [DefaultInfo(default_output = file)]
    return [DefaultInfo(default_outputs = checks, sub_targets = outputs)]

_guest = rule(
    impl = _guest_impl,
    attrs = {
        "hirsel": attrs.dep(providers = [RunInfo]),
        "arm_shell": attrs.option(attrs.dep(), default = None),
        "srcs": attrs.list(attrs.source()),
        "lib": attrs.list(attrs.source()),
        "_llvm": attrs.dep(default = "root//tools/buck2/native-toolchain:llvm"),
    },
)

def hirsel_guest_check(name, hirsel, **kwargs):
    _guest(
        name = name,
        hirsel = hirsel,
        arm_shell = "//tools/target-shell:base-shells[aarch64-unknown-linux-gnu]" if BUCK_HOST == "x86_64-unknown-linux-gnu" else None,
        srcs = native.glob([
            "compiler/*/*.hirsel", "compiler/*/hirsel.hcfg", "compiler/*/tests/*.hirsel",
            "core/core/**/*.hirsel", "core/std/**/*.hirsel",
        ]) + [
            "compiler/hirsel.hcfg", "compiler/hirsel.test.lock", "core/std/hirsel.hcfg",
            "tools/compiler_cycle/__init__.py", "tools/compiler_cycle/errors.py", "tools/compiler_cycle/seed.py",
            "tools/self-hosting/guest_build.hirsel", "tools/self-hosting/package_capture.py",
            "tools/self-hosting/guest_worker.py", "tools/self-hosting/guest_install.py",
        ],
        lib = ["//tools/lib:__init__.py", "//tools/lib:hashutil.py"],
        **kwargs
    )
