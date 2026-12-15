load("//tools/buck2:pool_execution.bzl", "PRIORITY", "pool_properties")

# Kiln scheduler trace, 2026-12-15. Sustained cores for sync (10 misses),
# exporter build (8) and projections (8) were 1.33, 2.35 and 0.19.
# Kiln allows bursts to twice the request. Retain the measured memory budgets.
SYNC_REQUEST = (2, 786432)
COMPILE_REQUEST = (2, 1048576)
PROJECT_REQUEST = (1, 786432)

def _platform(label, constraints, request):
    return ExecutionPlatformInfo(
        label = label,
        configuration = ConfigurationInfo(constraints = constraints, values = {}),
        executor_config = CommandExecutorConfig(
            local_enabled = False,
            remote_enabled = True,
            priority = PRIORITY,
            remote_execution_properties = pool_properties(*request),
            remote_execution_use_case = "hirsel",
            remote_output_paths = "output_paths",
        ),
    )

def _executor(ctx):
    compile = ctx.attrs.compile[ConstraintValueInfo]
    project = ctx.attrs.project[ConstraintValueInfo]

    # The first platform is what an action without a request resolves to.
    return [
        DefaultInfo(),
        ExecutionPlatformRegistrationInfo(platforms = [
            _platform(ctx.label.raw_target(), {}, SYNC_REQUEST),
            _platform(compile.label.raw_target(), {compile.setting.label: compile}, COMPILE_REQUEST),
            _platform(project.label.raw_target(), {project.setting.label: project}, PROJECT_REQUEST),
        ]),
    ]

preparation_executor = rule(impl = _executor, attrs = {
    "compile": attrs.dep(providers = [ConstraintValueInfo]),
    "project": attrs.dep(providers = [ConstraintValueInfo]),
})

def _action(ctx, mode, output, *inputs):
    ctx.actions.run(
        cmd_args("/usr/bin/python3", ctx.attrs.script, mode, output.as_output(), *inputs),
        category = "prepare_" + mode,
    )
    return [DefaultInfo(default_output = output)]

def _exporter(ctx):
    output = ctx.actions.declare_output("hirsel-config-export")
    return _action(ctx, "exporter", output, ctx.attrs.source, ctx.attrs.registry, ctx.attrs.rust, ctx.attrs.cargo)

_CHECKOUT = {
    "cargo": attrs.source(),
    "registry": attrs.source(),
    "rust": attrs.source(),
    "script": attrs.source(),
    "source": attrs.source(),
}

config_exporter = rule(impl = _exporter, attrs = _CHECKOUT)

def _projections(ctx):
    output = ctx.actions.declare_output("config-projections.json")
    return _action(ctx, "projections", output, ctx.attrs.exporter, ctx.attrs.request)

config_projections = rule(impl = _projections, attrs = {
    "exporter": attrs.source(),
    "request": attrs.source(),
    "script": attrs.source(),
})

def _build_inputs(ctx):
    output = ctx.actions.declare_output("build-inputs", dir = True)
    return _action(
        ctx,
        "sync",
        output,
        ctx.attrs.source,
        ctx.attrs.registry,
        ctx.attrs.rust,
        ctx.attrs.cargo,
        ctx.attrs.request,
        ctx.attrs.projections,
        ctx.attrs.tools,
    )

build_inputs = rule(impl = _build_inputs, attrs = _CHECKOUT | {
    "projections": attrs.source(),
    "request": attrs.source(),
    "tools": attrs.list(attrs.source()),
})

def preparation(request):
    """The request directory remote_prepare.py wrote, as three cached actions."""
    if not request:
        return
    config_exporter(
        name = "exporter",
        source = request + "/exporter/source.tar",
        registry = request + "/exporter/registry.tar",
        rust = request + "/rust.tar",
        cargo = request + "/cargo",
        script = "action.py",
        exec_compatible_with = [":compile"],
    )
    config_projections(
        name = "projections",
        exporter = ":exporter",
        request = request + "/projections.json",
        script = "action.py",
        exec_compatible_with = [":project"],
    )
    if native.glob([request + "/sync/request.json"]):
        build_inputs(
            name = "build-inputs",
            source = request + "/sync/source.tar",
            registry = request + "/sync/registry.tar",
            rust = request + "/rust.tar",
            cargo = request + "/cargo",
            request = request + "/sync/request.json",
            projections = ":projections",
            script = "action.py",
            tools = native.glob([request + "/sync/bin/*"]),
        )
