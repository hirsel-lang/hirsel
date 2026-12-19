"""Build, verify and pin the target-specific guest producers a toolchain installs."""

load("@root//tools/toolchain-dist:product.bzl", "BUCK_HOST")
load(":rust_rules.bzl", "SCRATCH_SH")

def _worker(ctx, sources, compiler, target, runtime):
    worker, manifest, providers, captured, verified = [
        ctx.actions.declare_output(target + "/" + name)
        for name in ["hirsel-guest", "guest.manifest", "guest.providers", "built", "verified"]
    ]
    cross = []
    if target != BUCK_HOST:
        cross = [cmd_args(ctx.attrs.arm[DefaultInfo].default_outputs[0], format = "{}/bin/aarch64-none-linux-gnu-gcc")]
    llvm = ctx.attrs._llvm[DefaultInfo].default_outputs[0]
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", 'set -eu; ' + SCRATCH_SH +
                 'export LLVM_SYS_231_PREFIX="$(cd "$1" && pwd)" TMPDIR="$scratch/tmp"; ' +
                 'mkdir -p "$TMPDIR"; cli="$(pwd)/$2"; runtime="$(pwd)/$3"; ' +
                 'bin="$(pwd)/$4"; manifest="$(pwd)/$5"; providers="$(pwd)/$6"; src="$7"; shift 7; ' +
                 'target="$1"; receipt="$(pwd)/$2"; shift 2; ' +
                 'if [ "$#" -gt 0 ]; then export PATH="$LLVM_SYS_231_PREFIX/bin:$PATH"; ' +
                 'set -- --backend llvm --cc "$(pwd)/$1"; else set -- --backend cranelift; fi; cd "$src"; ' +
                 'python3 -B tools/self-hosting/guest_install.py stage "$target" "$scratch/worker" "$manifest" "$providers"; ' +
                 '"$cli" build "$scratch/worker/hirsel-compiler" --offline --frozen --no-debug-bundle --target "$target" "$@" ' +
                 '--runtime "$runtime" --libraries "$(pwd)/core" --store "$scratch/store" -o "$bin" > /dev/null; ' +
                 'sha256sum "$bin" "$manifest" "$providers" > "$scratch/digests"; ' +
                 'echo "$target" > "$receipt"; cut -d" " -f1 "$scratch/digests" >> "$receipt"', "sh",
                 llvm, compiler, runtime[DefaultInfo].default_outputs[0],
                 worker.as_output(), manifest.as_output(), providers.as_output(), sources,
                 target, captured.as_output(), cross,
                 hidden = ctx.attrs._llvm_libraries[DefaultInfo].default_outputs),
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
    compiler = ctx.attrs.hirsel[DefaultInfo].default_outputs[0]
    outputs = {}
    checks = []
    for target, runtime in ctx.attrs.runtimes.items():
        row = _worker(ctx, sources, compiler, target, runtime)
        checks.append(row["pin"])
        for key, file in row.items():
            name = key if target == BUCK_HOST else target + "-" + key
            outputs[name] = [DefaultInfo(default_output = file)]
    return [DefaultInfo(default_outputs = checks, sub_targets = outputs)]

_guest = rule(
    impl = _guest_impl,
    attrs = {
        "hirsel": attrs.dep(),
        "runtimes": attrs.dict(attrs.string(), attrs.dep()),
        "arm": attrs.option(attrs.dep(), default = None),
        "srcs": attrs.list(attrs.source()),
        "lib": attrs.list(attrs.source()),
        "_llvm": attrs.dep(default = "root//tools/buck2/native-toolchain:llvm"),
        "_llvm_libraries": attrs.dep(default = "toolchains//:llvm-libraries"),
    },
)

def hirsel_guest_check(name, hirsel, base_runtime, **kwargs):
    runtimes = {BUCK_HOST: base_runtime}
    arm = None
    if BUCK_HOST == "x86_64-unknown-linux-gnu":
        runtimes["aarch64-unknown-linux-gnu"] = "//:hirsel-core-rt-base-archives[aarch64]"
        arm = "//tools/buck2/native-toolchain:arm"
    _guest(
        name = name,
        hirsel = hirsel,
        runtimes = runtimes,
        arm = arm,
        srcs = native.glob([
            "compiler/*/*.hirsel", "compiler/*/hirsel.hcfg", "compiler/*/tests/*.hirsel",
            "core/core/**/*.hirsel", "core/std/**/*.hirsel",
        ]) + [
            "compiler/hirsel.hcfg", "compiler/hirsel.test.lock", "core/std/hirsel.hcfg",
            "tools/compiler_cycle/__init__.py", "tools/compiler_cycle/errors.py", "tools/compiler_cycle/seed.py",
            "tools/self-hosting/guest_worker.py", "tools/self-hosting/guest_install.py",
        ],
        lib = ["//tools/lib:__init__.py", "//tools/lib:hashutil.py"],
        **kwargs
    )
