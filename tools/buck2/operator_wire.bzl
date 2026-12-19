"""Generate the launcher and compiler identity input from the pinned plans worker."""

def _operator_wire_impl(ctx):
    out = ctx.actions.declare_output("wire", dir = True)
    ctx.actions.run(
        cmd_args("/bin/sh", "-c", 'set -eu; plans="$1"; out="$2"; shift 2; mkdir -p "$out"; : > "$out/operator_wire.rs"; ' +
                 'for f in "$@"; do name="${f##*/}"; { printf "%s\\n" "${name%.hirsel}"; cat "$f"; } | "$plans" operator-wire >> "$out/operator_wire.rs"; done',
                 "sh", ctx.attrs.plans[DefaultInfo].default_outputs[0], out.as_output(), ctx.attrs.schemas),
        category = "operator_wire",
    )
    return [DefaultInfo(
        default_output = out,
        sub_targets = {"source": [DefaultInfo(default_output = out.project("operator_wire.rs"))]},
    )]

_operator_wire = rule(
    impl = _operator_wire_impl,
    attrs = {
        "plans": attrs.exec_dep(default = "root//:hirsel-plans"),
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
            "core/programs/platform/operator-placement-review.hirsel",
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
