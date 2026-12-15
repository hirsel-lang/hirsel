"""Canonical Rust configurations for host code and compiler test tools.

Proc macros and build scripts must not acquire the calling target's pool budget:
the same serde metadata can be loaded by compiles using different reservations.
"""

def _host_transition_impl(ctx):
    budget = ctx.attrs.budget[ConstraintSettingInfo]
    panic = ctx.attrs.panic[ConstraintSettingInfo]
    profile = ctx.attrs.profile[ConstraintValueInfo]
    cpu = ctx.attrs.cpu[ConstraintValueInfo]
    configuration_name = ctx.attrs.configuration_name
    extra_constraints = [dep[ConstraintValueInfo] for dep in ctx.attrs.extra_constraints]
    fixed = ctx.attrs.fixed
    def apply(platform):
        constraints = {} if fixed else dict(platform.configuration.constraints)
        constraints.pop(budget.label, None)
        constraints.pop(panic.label, None)
        for value in [profile, cpu] + extra_constraints:
            constraints[value.setting.label] = value
        return PlatformInfo(
            label = configuration_name,
            configuration = ConfigurationInfo(constraints = constraints, values = {} if fixed else platform.configuration.values),
        )
    return [DefaultInfo(), TransitionInfo(impl = apply)]

host_transition = rule(
    impl = _host_transition_impl,
    attrs = {
        "fixed": attrs.bool(default = False),
        "extra_constraints": attrs.list(attrs.dep(providers = [ConstraintValueInfo]), default = []),
        "configuration_name": attrs.string(default = "hirsel-rust-host"),
        "budget": attrs.dep(providers = [ConstraintSettingInfo]),
        "panic": attrs.dep(providers = [ConstraintSettingInfo]),
        "profile": attrs.dep(providers = [ConstraintValueInfo]),
        "cpu": attrs.dep(providers = [ConstraintValueInfo]),
    },
    is_configuration_rule = True,
)
