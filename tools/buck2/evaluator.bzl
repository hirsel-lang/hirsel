"""Closed compiler programs, compiler identity, and the independently verified evaluator package."""

load("@prelude//:artifacts.bzl", "ArtifactGroupInfo")

def _compiler_identity_impl(ctx):
    entries = {}
    for artifact in ctx.attrs.inputs:
        path = artifact.short_path
        if path in entries:
            fail("duplicate compiler source input: " + path)
        entries[path] = artifact
    for path, artifact in ctx.attrs.input_files.items():
        if path in entries:
            fail("duplicate compiler source input: " + path)
        entries[path] = artifact
    for prefix, group in ctx.attrs.input_groups.items():
        for artifact in group[ArtifactGroupInfo].artifacts:
            path = prefix + "/" + artifact.short_path
            if path in entries:
                fail("duplicate compiler source input: " + path)
            entries[path] = artifact
    manifest = ctx.actions.write_json(
        "compiler-source-manifest.json",
        [[path, artifact] for path, artifact in sorted(entries.items())],
        with_inputs = True,
    )
    checker = ctx.actions.declare_output("checker.digest")
    darwin = ctx.actions.declare_output("darwin-aarch64.digest")
    if ctx.attrs.operator_wire == None or ctx.attrs.bundled == None:
        fail("compiler-identity requires resolved operator_wire and bundled build scripts for this platform")
    ctx.actions.run(
        cmd_args(
            "/usr/bin/python3",
            ctx.attrs._script,
            "--identity",
            manifest,
            ctx.attrs.lists,
            ctx.attrs.operator_wire[DefaultInfo].default_outputs[0],
            ctx.attrs.bundled[DefaultInfo].default_outputs[0],
            checker.as_output(),
            darwin.as_output(),
        ),
        category = "compiler_identity",
        allow_cache_upload = True,
    )
    return [DefaultInfo(
        default_output = checker,
        sub_targets = {
            "checker": [DefaultInfo(default_output = checker)],
            "darwin-aarch64": [DefaultInfo(default_output = darwin)],
        },
    )]

_compiler_identity = rule(
    impl = _compiler_identity_impl,
    attrs = {
        "bundled": attrs.option(attrs.dep(), default = None),
        "input_files": attrs.dict(attrs.string(), attrs.source()),
        "input_groups": attrs.dict(attrs.string(), attrs.dep(providers = [ArtifactGroupInfo])),
        "inputs": attrs.list(attrs.source()),
        "lists": attrs.source(),
        "operator_wire": attrs.option(attrs.dep(), default = None),
        "_script": attrs.source(default = "root//tools/buck2:compiler_source.py"),
    },
)

def _compiler_x86_closure_impl(ctx):
    out = ctx.actions.declare_output("x86-closure.digest")
    ctx.actions.run(
        cmd_args(
            "/usr/bin/python3",
            ctx.attrs._script,
            "--x86-closure",
            ctx.attrs.evidence[DefaultInfo].default_outputs[0],
            out.as_output(),
        ),
        category = "compiler_identity",
        allow_cache_upload = True,
    )
    return [DefaultInfo(default_output = out)]

_compiler_x86_closure = rule(
    impl = _compiler_x86_closure_impl,
    attrs = {
        "evidence": attrs.dep(),
        "_script": attrs.source(default = "root//tools/buck2:compiler_source.py"),
    },
)

def hirsel_compiler_identity(name, x86_closure_name, inputs, input_files, input_groups, lists, operator_wire, bundled, foreign_x86_closure):
    _compiler_identity(
        name = name,
        inputs = inputs,
        input_files = input_files,
        input_groups = input_groups,
        lists = lists,
        operator_wire = operator_wire,
        bundled = bundled,
        visibility = ["PUBLIC"],
    )
    _compiler_x86_closure(
        name = x86_closure_name,
        evidence = foreign_x86_closure,
        visibility = ["PUBLIC"],
    )

_COMPILER_WORKERS = ("archive_object", "diagnostic", "test_selection")

def _eval_package_impl(ctx):
    inputs = {src.short_path: src for src in ctx.attrs.sources}
    if ctx.attrs.program in _COMPILER_WORKERS:
        # Use the compiler's module verbatim as the single closed guest module.
        name = ctx.attrs.program
        inputs["compiler/hirsel-guest-eval/" + name + ".hirsel"] = inputs.pop("compiler/hirsel-compiler/" + name + ".hirsel")
    tree = ctx.actions.symlinked_dir("inputs", inputs)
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
    for name in _COMPILER_WORKERS:
        workers[name] = "compiler/hirsel-compiler/" + name + ".hirsel"
    common = ["core/core/**/*.hirsel", "compiler/hirsel-source/*.hirsel"]
    std = ["core/std/**/*.hirsel", "core/std/hirsel.hcfg"]
    tests = ["core/core/tests/**", "core/std/tests/**"]
    _eval_package(
        name = "eval-package",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["compiler/hirsel-guest-eval/*.hirsel"], exclude = tests + ["compiler/**/*_laws.hirsel", "compiler/hirsel-guest-eval/lock_inspect.hirsel"] + workers.values()),
    )
    _eval_package(
        name = "operator-wire-package",
        program = "operator_wire",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["compiler/hirsel-operator-wire/wire.hirsel"], exclude = tests),
    )
    _eval_package(
        name = "edge-policy-package",
        program = "edge_policy",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["core/programs/runner/edge-policy-schema.hirsel", "core/programs/runner/edge-policy-wire.hirsel"], exclude = tests),
    )
    _eval_package(
        name = "dev-front-package",
        program = "dev_front",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["core/programs/runner/dev-front.hirsel"], exclude = tests),
    )
    _eval_package(
        name = "dns-grant-package",
        program = "dns_grant",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["core/programs/runner/dns-grant-schema.hirsel", "core/programs/runner/dns-grant-wire.hirsel"], exclude = tests),
    )
    _eval_package(
        name = "post-release-package",
        program = "post_release",
        scratch_sh = scratch_sh,
        sources = native.glob(common + std + ["crates/hirsel-prof/src/query/post_release/*.hirsel"], exclude = tests),
    )
    lock_guest = [
        "compiler/hirsel-guest-eval/" + f + ".hirsel"
        for f in [
            "lock_inspect", "crypto", "digests", "ml_verify", "argon2_kernel", "argon2_blake",
            "argon2_block", "meter", "exec", "guest", "hook_ops", "signatures", "storage",
            "machine", "guest_image", "cleanup", "packed", "stream", "maps", "scalar", "vectors",
            "sink", "origins", "validate", "plan", "witness", "decode",
        ]
    ]
    for name, source in workers.items():
        inputs = common + [source] + (lock_guest if name == "release_manifest" else []) + (std if name in ["ci_oidc", "package_consent", "sizing_evidence", "dns_providers", "docs_library", "dev_classes", "dev_history_desk", "dev_history_image", "lean_syntax", "compute_descriptor", "interface_view", "request_envelope", "mcp_schema", "saved_plan", "show_settings", "suggestions", "operator_preview", "tape_report", "tape_verdict", "test_report", "test_session_row", "package_report", "release_manifest"] else [])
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
        sources = native.glob(common + std + ["compiler/hirsel-registry-check/*.hirsel"], exclude = tests + ["compiler/**/*_law.hirsel"]),
    )
