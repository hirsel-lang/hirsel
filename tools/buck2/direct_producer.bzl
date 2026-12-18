"""One development fixed point. The release CLI crossing is a separate operation."""

DirectProducerInfo = provider(fields = ["state", "lock_sha256"])

def _producer(ctx):
    state = ctx.actions.declare_output("direct", dir = True)
    command = cmd_args(
        "/usr/bin/python3", "-IB", ctx.attrs.driver, "--output", state.as_output(),
        hidden = ctx.attrs.sources,
    )
    views = {}
    if ctx.attrs.lock != None:
        command.add("--seed", ctx.attrs.seed, "--shell", ctx.attrs.shell,
                    "--lock", ctx.attrs.lock, "--lock-sha256", ctx.attrs.lock_sha256)
        pin = ctx.actions.write("lock.sha256", ctx.attrs.lock_sha256 + "\n")
        views["lock-sha256"] = [DefaultInfo(default_output = pin)]
    ctx.actions.run(command, category = "direct_producer")
    obj = ctx.actions.declare_output("baseline-fma.o")
    ctx.actions.run(
        cmd_args(
            "/usr/bin/python3", "-IB", ctx.attrs.fma, state, ctx.attrs.lock_sha256 or "",
            cmd_args(ctx.attrs.llvm[DefaultInfo].default_outputs[0], format = "{}/bin/llvm-nm"),
            obj.as_output(),
            hidden = ctx.attrs.sources + ctx.attrs.fma_sources + [ctx.attrs.driver],
        ),
        category = "baseline_fma",
    )
    views["baseline-fma"] = [DefaultInfo(default_output = obj)]
    return [
        DefaultInfo(default_output = state, sub_targets = views),
        DirectProducerInfo(state = state, lock_sha256 = ctx.attrs.lock_sha256),
    ]

_direct_producer = rule(
    impl = _producer,
    attrs = {
        "driver": attrs.source(),
        "fma": attrs.source(),
        "fma_sources": attrs.list(attrs.source()),
        "llvm": attrs.exec_dep(default = "toolchains//:clang"),
        "sources": attrs.list(attrs.source()),
        "seed": attrs.option(attrs.source(), default = None),
        "shell": attrs.option(attrs.source(), default = None),
        "lock": attrs.option(attrs.source(), default = None),
        "lock_sha256": attrs.option(attrs.string(), default = None),
    },
)

def hirsel_direct_producer(name, binding = None):
    inputs = {} if binding == None else {
        "seed": binding.seed,
        "shell": binding.shell,
        "lock": binding.lock,
        "lock_sha256": binding.lock_sha256,
    }
    _direct_producer(
        name = name,
        driver = "tools/compiler_cycle/declared.py",
        fma = "tools/compiler_cycle/baseline_fma.py",
        fma_sources = ["tools/self-hosting/baseline_fma.hirsel", "tools/self-hosting/fma_leaf.hirsel"],
        sources = native.glob([
            "compiler/hirsel-compiler/*.hirsel",
            "compiler/hirsel-source/*.hirsel",
        ]) + [
            "compiler/hirsel.hcfg", "compiler/hirsel.lock",
            "compiler/hirsel-compiler/hirsel.hcfg", "compiler/hirsel-source/hirsel.hcfg",
            "tools/self-hosting/bootstrap.py",
            "tools/compiler_cycle/__init__.py", "tools/compiler_cycle/errors.py",
            "tools/compiler_cycle/producer.py", "tools/compiler_cycle/seed.py", "tools/compiler_cycle/session.py",
            "//tools/lib:__init__.py", "//tools/lib:atomic.py", "//tools/lib:hashutil.py",
        ],
        **inputs
    )
