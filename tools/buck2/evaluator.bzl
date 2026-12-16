"""Closed compiler programs and the independently verified evaluator package."""

def _eval_package_impl(ctx):
    tree = ctx.actions.symlinked_dir("inputs", {src.short_path: src for src in ctx.attrs.sources})
    package = ctx.actions.declare_output("evaluator.ir")
    producer = ctx.attrs.producer[DefaultInfo].default_outputs[0]
    evaluator = ctx.attrs.program == "evaluator"
    digest = None if evaluator else ctx.actions.declare_output("evaluator.digest")
    ctx.actions.run(
        cmd_args("/bin/sh", "-ec", ctx.attrs.scratch_sh + 'exec "$@" "$scratch"', "sh",
                 producer, tree, package.as_output(), ctx.attrs.program, [] if evaluator else [digest.as_output()]),
        category = "closed_evaluator",
        env = {"HIRSEL_NO_RESIDENT": "1", "HIRSEL_JOBS": "1"},
    )
    if not evaluator:
        return [DefaultInfo(default_output = package, sub_targets = {"digest": [DefaultInfo(default_output = digest)]})]
    # The verifier pin depends only on the executable. Even a cached package
    # must pass this verifier before its bytes can be embedded with a seal.
    verifier = ctx.actions.declare_output("evaluator.verifier")
    seal = ctx.actions.declare_output("evaluator.seal")
    ctx.actions.run(cmd_args(producer, "--verifier", verifier.as_output()), category = "evaluator_verifier")
    ctx.actions.run(cmd_args(producer, "--seal-evaluator", package, seal.as_output()), category = "seal_evaluator")
    return [DefaultInfo(default_output = package, sub_targets = {
        "seal": [DefaultInfo(default_output = seal)],
        "verifier": [DefaultInfo(default_output = verifier)],
    })]

_eval_package = rule(
    impl = _eval_package_impl,
    attrs = {
        "scratch_sh": attrs.string(),
        "program": attrs.string(default = "evaluator"),
        "producer": attrs.transition_dep(cfg = "root//tools/buck2:eval_transition", default = "root//:eval-package-producer"),
        "sources": attrs.list(attrs.source()),
    },
)

def evaluator_packages(scratch_sh):
    workers = {name: "compiler/hirsel-guest-eval/" + name + ".hirsel" for name in ["app_image", "submission", "module_plan", "compute_descriptor", "compute_frame", "compute_map", "compute_operations", "compute_signature", "compute_parity_plan", "compiler_flags_plan", "aws_endpoint", "cache_cli", "fleet_cli", "fleet_settings", "net_allowances", "ci_oidc", "git_source", "dev_classes", "dev_history_desk", "dev_history_image", "dev_session_plan", "graph_delta", "package_add_options", "package_consent", "diagnostic", "dns_providers", "doc_examples", "docs_library", "eval_desk_package", "eval_replay", "lean_bindings", "lean_audit", "lean_syntax", "lean_stmt_emit", "lean_expr_emit", "lean_extract", "foreign_header", "foreign_imports", "foreign_late_load", "interface_view", "request_envelope", "request_fix", "request_output_plan", "rebind_plan", "recipe_grants", "remote_build_plan", "remote_test_client_plan", "remote_test_snapshot_plan", "remote_test_worker_plan", "environment_plan", "internal_route", "lsp_format", "mcp_schema", "place_url", "resident_route", "saved_plan", "show_settings", "sim_boundary", "sim_flags", "sizing_evidence", "source_tree", "suggestions", "operator_preview", "tape_report", "tape_verdict", "test_report", "test_selection", "test_session_row", "package_report", "release_manifest", "elf_strip", "release_partition", "std_partition", "std_record_select", "std_side_select", "launch_config"]}
    common = ["core/core/**/*.hirsel", "compiler/hirsel-source/*.hirsel"]
    std = ["core/std/**/*.hirsel", "core/std/hirsel.hcfg"]
    tests = ["core/core/tests/**", "core/std/tests/**"]
    _eval_package(
        name = "eval-package",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["compiler/hirsel-guest-eval/*.hirsel"], exclude = tests + ["compiler/**/*_laws.hirsel"] + workers.values()),
    )
    for name, source in workers.items():
        inputs = common + [source] + (std if name in ["ci_oidc", "dns_providers", "dev_classes", "dev_history_desk", "dev_history_image", "lean_syntax", "compute_descriptor", "interface_view", "request_envelope", "mcp_schema", "saved_plan", "show_settings", "suggestions", "operator_preview", "tape_report", "tape_verdict", "test_report", "test_session_row", "package_report", "release_manifest"] else [])
        _eval_package(
            name = name.replace("_", "-") + "-package",
            program = name,
            scratch_sh = scratch_sh,
            sources = native.glob(inputs, exclude = tests),
        )
    _eval_package(
        name = "registry-package",
        program = "registry",
        scratch_sh = scratch_sh,
        sources = native.glob(common + ["compiler/hirsel-registry-check/*.hirsel"], exclude = tests + ["compiler/**/*_law.hirsel"]),
    )
