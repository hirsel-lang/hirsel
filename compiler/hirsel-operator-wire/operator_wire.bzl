"""Generate the launcher and compiler identity input from one pinned program."""

OPERATOR_WIRE_MAPPED_SRCS = {
    "//:operator-wire[source]": "crates/hirsel-cli-launcher/operator_wire.rs",
}

def _operator_wire_impl(ctx):
    out = ctx.actions.declare_output("wire", dir = True)
    ctx.actions.run(
        cmd_args(ctx.attrs.producer[DefaultInfo].default_outputs[0], "--operator-wire",
                 ctx.attrs.program, ctx.attrs.digest, out.as_output(), ctx.attrs.schemas),
        category = "operator_wire",
    )
    return [DefaultInfo(
        default_output = out,
        sub_targets = {"source": [DefaultInfo(default_output = out.project("operator_wire.rs"))]},
    )]

_operator_wire = rule(
    impl = _operator_wire_impl,
    attrs = {
        "producer": attrs.transition_dep(cfg = "root//tools/buck2:eval_transition", default = "root//:eval-package-producer"),
        "program": attrs.source(default = "root//:operator-wire-package"),
        "digest": attrs.source(default = "root//:operator-wire-package[digest]"),
        "schemas": attrs.list(attrs.source()),
    },
)

def operator_wire():
    _operator_wire(
        name = "operator-wire",
        schemas = [
            "core/programs/runner/edge-policy-schema.hirsel",
            "core/programs/platform/operator.hirsel",
            "core/programs/platform/operator-cut-pin.hirsel",
            "core/core/places.hirsel",
            "core/programs/store/restore-plan.hirsel",
            "core/programs/store/restore-cut-output.hirsel",
            "core/programs/store/store-page-inventory.hirsel",
            "core/programs/runner/runner.hirsel",
            "core/programs/runner/runner-participating.hirsel",
            "core/programs/runner/runner-permissions.hirsel",
            "core/programs/runner/runner-startup.hirsel",
            "core/programs/runner/runner-local-status.hirsel",
            "core/programs/runner/runner-execution-history.hirsel",
            "core/programs/runner/runner-front-edge.hirsel",
            "core/programs/runner/runner-front-supervised.hirsel",
            "core/programs/runner/runner-wire-opening.hirsel",
            "core/std/http_origin.hirsel",
        ],
    )
