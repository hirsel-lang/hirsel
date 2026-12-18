//! Closed evaluator package producer. Its only inputs are the fixed library
//! and module inventories staged by the build. No project, manifest resolver,
//! resident worker or shared store participates in this check.
use hirsel_core_check::{CheckRequest, Driver, LibraryInput, Meter, package};
use hirsel_core_ids::{CompilerIdentity, ContentHash, DefPath, encoding};
use hirsel_core_ir::{FuncId, Module};
use hirsel_core_layout::{BuildTarget, Target};
use hirsel_core_resolve::{CorpusManifest, PackageManifest};
use std::io;
use std::path::Path;

fn modules(
    root: &Path,
    name: &str,
    files: &[(&str, &str)],
    dependencies: &[&str],
) -> PackageManifest {
    PackageManifest::mapped(
        root,
        package(name),
        files
            .iter()
            .map(|(file, module)| (format!("{file}.hirsel"), module.to_string()))
            .collect(),
        false,
        dependencies.iter().map(|dep| package(dep)).collect(),
    )
}

fn verifier() -> io::Result<[u8; 32]> {
    let mut sha = hirsel_core_ids::sha256::Sha256Writer::default();
    io::copy(
        &mut std::fs::File::open(std::env::current_exe()?)?,
        &mut sha,
    )?;
    Ok(sha.finish())
}

fn seal_evaluator(bytes: &[u8]) -> io::Result<ContentHash> {
    let mut rest = bytes;
    for name in ["document", "rule"] {
        let ((_, module), tail) = encoding::read_compact_prefix::<(FuncId, Module)>(rest)?;
        hirsel_core_ir::wf::module(&module)
            .map_err(|why| io::Error::other(format!("{name}: {why}")))?;
        rest = tail;
    }
    if !rest.is_empty() {
        return Err(io::Error::other("trailing evaluator bytes"));
    }
    Ok(ContentHash::of_parts(
        "hirsel.verified-evaluator.v1",
        [verifier()?.as_slice(), bytes],
    ))
}

const OPERATOR_WIRE: &str = "hirsel.operator-wire.v1";

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [flag, output] = args.as_slice()
        && flag == "--verifier"
    {
        return std::fs::write(output, verifier()?);
    }
    if let [flag, package, output] = args.as_slice()
        && flag == "--seal-evaluator"
    {
        let seal = seal_evaluator(&std::fs::read(package)?)?;
        return std::fs::write(output, seal.0);
    }
    if let [flag, program, digest, output, files @ ..] = args.as_slice()
        && flag == "--operator-wire"
        && !files.is_empty()
    {
        let bytes = std::fs::read(program)?;
        let pin: [u8; 32] = std::fs::read(digest)?
            .try_into()
            .map_err(|_| io::Error::other("invalid operator wire pin"))?;
        let run = hirsel_core_eval::validate::prepare_program(OPERATOR_WIRE, &bytes, &pin)
            .map_err(io::Error::other)?;
        let mut result = Vec::new();
        for file in files {
            let path = Path::new(file);
            let name = path
                .file_stem()
                .ok_or_else(|| io::Error::other("missing schema name"))?;
            let mut input = name.as_encoded_bytes().to_vec();
            input.push(b'\n');
            input.extend(std::fs::read(path)?);
            result.extend(
                run(input).map_err(|why| io::Error::other(format!("{}: {why}", path.display())))?,
            );
        }
        std::fs::create_dir_all(output)?;
        return std::fs::write(Path::new(output).join("operator_wire.rs"), result);
    }
    let [sources, output, program, digest @ .., scratch] = args.as_slice() else {
        return Err(io::Error::other(
            "expected staged sources, output, program, optional digest and work directory",
        ));
    };
    let sources = Path::new(sources);
    let mut packages = vec![
        modules(
            &sources.join("compiler/hirsel-source"),
            "hirsel.ai/source",
            &[
                ("lex", "lex"),
                ("number", "number"),
                ("hcfg", "hcfg"),
                ("keys", "hcfg"),
                ("syntax", "syntax"),
                ("syntax_items", "syntax"),
            ],
            &["core"],
        ),
        PackageManifest::directory(&sources.join("core/core"), package("core"), true)?,
    ];
    let (worker, entry);
    let (domain, roots): (Option<&str>, &[&str]) = if program == "registry" {
        packages.push(CheckRequest::source_std(&sources.join("core/std"))?);
        packages.insert(
            0,
            modules(
                &sources.join("compiler/hirsel-registry-check"),
                "hirsel.ai/registry_check",
                &[
                    ("manifest", "manifest"),
                    ("closure", "manifest"),
                    ("reply", "manifest"),
                ],
                &["core", "std", "hirsel.ai/source"],
            ),
        );
        (
            Some("hirsel.registry-check.v3"),
            &["hirsel.ai/registry_check@1/manifest/worker"],
        )
    } else if program == "post_release" {
        packages.push(CheckRequest::source_std(&sources.join("core/std"))?);
        packages.insert(
            0,
            modules(
                &sources.join("crates/hirsel-prof/src/query/post_release"),
                "hirsel.ai/prof",
                &[("report", "post_release"), ("intervals", "post_release")],
                &["core", "std"],
            ),
        );
        (
            Some("hirsel.post-release.v1"),
            &["hirsel.ai/prof@1/post_release/worker"],
        )
    } else if program == "operator_wire" {
        packages.push(CheckRequest::source_std(&sources.join("core/std"))?);
        packages.insert(
            0,
            modules(
                &sources.join("compiler/hirsel-operator-wire"),
                "hirsel.ai/operator_wire",
                &[("wire", "wire")],
                &["core", "std", "hirsel.ai/source"],
            ),
        );
        (
            Some(OPERATOR_WIRE),
            &["hirsel.ai/operator_wire@1/wire/worker"],
        )
    } else if let Some((files, domain, root)) = match program.to_str() {
        Some("edge_policy") => Some((
            &[
                ("edge-policy-schema", "runner"),
                ("edge-policy-wire", "runner"),
            ][..],
            "hirsel.edge-policy.v1",
            &["runner@1/runner/encode_edge_policies"][..],
        )),
        Some("dev_front") => Some((
            &[("dev-front", "runner")][..],
            "hirsel.dev-front.v1",
            &["runner@1/runner/dev_front"][..],
        )),
        Some("dns_grant") => Some((
            &[("dns-grant-schema", "runner"), ("dns-grant-wire", "runner")][..],
            "hirsel.dns-grant.v1",
            &["runner@1/runner/encode_dns_wire"][..],
        )),
        _ => None,
    } {
        packages.push(CheckRequest::source_std(&sources.join("core/std"))?);
        packages.insert(
            0,
            modules(
                &sources.join("core/programs/runner"),
                "runner",
                files,
                &["core", "std"],
            ),
        );
        (Some(domain), root)
    } else if program == "evaluator" {
        packages.push(CheckRequest::source_std(&sources.join("core/std"))?);
        packages.insert(
            0,
            modules(
                &sources.join("compiler/hirsel-guest-eval"),
                "hirsel.ai/guest_eval",
                &[
                    ("crypto", "hook_ops"),
                    ("digests", "hook_ops"),
                    ("ml_verify", "ml_verify"),
                    ("argon2_kernel", "hook_kernel"),
                    ("argon2_blake", "hook_blake"),
                    ("argon2_block", "hook_block"),
                    ("meter", "meter"),
                    ("exec", "exec"),
                    ("hook_ops", "hook_ops"),
                    ("signatures", "hook_ops"),
                    ("storage", "hook_ops"),
                    ("machine", "hook_ops"),
                    ("cleanup", "hook_ops"),
                    ("packed", "hook_ops"),
                    ("stream", "hook_ops"),
                    ("maps", "hook_ops"),
                    ("scalar", "hook_ops"),
                    ("vectors", "hook_ops"),
                    ("sink", "hook_ops"),
                    ("origins", "validate"),
                    ("evaluator", "evaluator"),
                    ("validate", "validate"),
                    ("plan", "plan"),
                    ("witness", "witness"),
                    ("decode", "decode"),
                    ("component", "component"),
                ],
                &["core", "std", "hirsel.ai/source"],
            ),
        );
        (
            None,
            &[
                "hirsel.ai/guest_eval@1/evaluator/document",
                "hirsel.ai/guest_eval@1/evaluator/rule",
            ],
        )
    } else {
        let name = program.to_str().unwrap_or_default();
        let domain = match name {
            "aws_endpoint" => "hirsel.aws-endpoint.v1",
            "fleet_cli" => "hirsel.fleet-cli.v1",
            "fleet_settings" => "hirsel.fleet-settings.v1",
            "net_allowances" => "hirsel.net-allowances.v1",
            "ci_oidc" => "hirsel.ci-oidc.v1",
            "git_source" => "hirsel.git-source.v1",
            "graph_delta" => "hirsel.graph-delta.v1",
            "package_add_options" => "hirsel.package-add-options.v1",
            "package_consent" => "hirsel.package-consent.v1",
            "sizing_evidence" => "hirsel.sizing-evidence.v1",
            "source_tree" => "hirsel.source-tree.v1",
            "suggestions" => "hirsel.suggestions.v1",
            "compute_descriptor" => "hirsel.compute-descriptor.v1",
            "compute_frame" => "hirsel.compute-frame.v1",
            "compute_map" => "hirsel.compute-map.v1",
            "compute_operations" => "hirsel.compute-operations.v1",
            "compute_signature" => "hirsel.compute-signature.v1",
            "package_report" => "hirsel.package-report.v1",
            "release_manifest" => "hirsel.release-manifest.v1",
            "elf_strip" => "hirsel.elf-strip.v1",
            "archive_object" => "hirsel.archive-object.v1",
            "release_partition" => "hirsel.release-partition.v1",
            "std_partition" => "hirsel.std-partition.v1",
            "std_record_select" => "hirsel.std-record-select.v1",
            "std_side_select" => "hirsel.std-side-select.v1",
            "launch_config" => "hirsel.launch-config.v1",
            "operator_preview" => "hirsel.operator-preview.v1",
            "tape_report" => "hirsel.tape-report.v1",
            "tape_verdict" => "hirsel.tape-verdict.v1",
            "test_report" => "hirsel.test-report.v1",
            "lean_bindings" => "hirsel.lean-bindings.v1",
            "lean_audit" => "hirsel.lean-audit.v1",
            "lean_syntax" => "hirsel.lean-syntax.v1",
            "lean_stmt_emit" => "hirsel.lean-stmt-emit.v1",
            "lean_expr_emit" => "hirsel.lean-expr-emit.v1",
            "lean_extract" => "hirsel.lean-extract.v1",
            "app_image" => "hirsel.app-image.v1",
            "cache_cli" => "hirsel.cache-cli.v1",
            "dev_classes" => "hirsel.dev-classes.v1",
            "dev_history_desk" => "hirsel.dev-history-desk.v1",
            "dev_history_image" => "hirsel.dev-history-image.v1",
            "dev_session_plan" => "hirsel.dev-session-plan.v1",
            "diagnostic" => "hirsel.diagnostic.v1",
            "dns_providers" => "hirsel.dns-providers.v1",
            "doc_examples" => "hirsel.doc-examples.v1",
            "docs_library" => "hirsel.docs-library.v1",
            "eval_desk_package" => "hirsel.eval-desk-package.v1",
            "eval_replay" => "hirsel.eval-replay.v1",
            "foreign_header" => "hirsel.foreign-header.v1",
            "foreign_imports" => "hirsel.foreign-imports.v1",
            "foreign_late_load" => "hirsel.foreign-late-load.v1",
            "interface_view" => "hirsel.interface-view.v1",
            "request_envelope" => "hirsel.request-envelope.v1",
            "request_output_plan" => "hirsel.request-output-plan.v1",
            "request_fix" => "hirsel.request-fix.v1",
            "rebind_plan" => "hirsel.rebind-plan.v1",
            "recipe_grants" => "hirsel.recipe-grants.v1",
            "remote_build_plan" => "hirsel.remote-build-plan.v1",
            "remote_test_client_plan" => "hirsel.remote-test-client-plan.v1",
            "remote_test_snapshot_plan" => "hirsel.remote-test-snapshot-plan.v1",
            "remote_test_worker_plan" => "hirsel.remote-test-worker-plan.v1",
            "environment_plan" => "hirsel.environment-plan.v1",
            "compute_parity_plan" => "hirsel.compute-parity-plan.v1",
            "compiler_flags_plan" => "hirsel.compiler-flags-plan.v1",
            "internal_route" => "hirsel.internal-route.v1",
            "show_settings" => "hirsel.show-settings.v1",
            "sim_boundary" => "hirsel.sim-boundary.v1",
            "test_selection" => "hirsel.test-selection.v1",
            "test_session_row" => "hirsel.test-session-row.v1",
            "sim_flags" => "hirsel.sim-flags.v1",
            "lsp_format" => "hirsel.lsp-format.v1",
            "mcp_schema" => "hirsel.mcp-schema.v1",
            "place_url" => "hirsel.place-url.v1",
            "resident_route" => "hirsel.resident-route.v1",
            "saved_plan" => "hirsel.saved-plan.v1",
            "submission" => "hirsel.guest-submission.v4",
            "module_plan" => "hirsel.module-plan.v2",
            _ => return Err(io::Error::other("unknown closed program")),
        };
        // The build stages core/std only for workers that import it, so the
        // staged tree is the sole std selector. A staged std without its
        // complete inventory fails in source_std.
        let std = sources.join("core/std");
        let deps: &[&str] = if std.try_exists()? {
            packages.push(CheckRequest::source_std(&std)?);
            if name == "release_manifest" {
                &["core", "std", "hirsel.ai/source"]
            } else {
                &["core", "std"]
            }
        } else {
            &["core"]
        };
        let mut files: Vec<(&str, &str)> = vec![(name, name)];
        if name == "release_manifest" {
            files.extend([
                ("lock_inspect", "release_manifest"),
                ("crypto", "hook_ops"),
                ("digests", "hook_ops"),
                ("ml_verify", "ml_verify"),
                ("argon2_kernel", "hook_kernel"),
                ("argon2_blake", "hook_blake"),
                ("argon2_block", "hook_block"),
                ("meter", "meter"),
                ("exec", "exec"),
                ("guest", "guest"),
                ("hook_ops", "hook_ops"),
                ("signatures", "hook_ops"),
                ("storage", "hook_ops"),
                ("machine", "hook_ops"),
                ("guest_image", "hook_ops"),
                ("cleanup", "hook_ops"),
                ("packed", "hook_ops"),
                ("stream", "hook_ops"),
                ("maps", "hook_ops"),
                ("scalar", "hook_ops"),
                ("vectors", "hook_ops"),
                ("sink", "hook_ops"),
                ("origins", "validate"),
                ("validate", "validate"),
                ("plan", "plan"),
                ("witness", "witness"),
                ("decode", "decode"),
            ]);
        }
        packages.insert(
            0,
            modules(
                &sources.join("compiler/hirsel-guest-eval"),
                "hirsel.ai/guest_eval",
                &files,
                deps,
            ),
        );
        worker = format!("hirsel.ai/guest_eval@1/{name}/worker");
        entry = [worker.as_str()];
        (Some(domain), &entry)
    };
    let inputs = CorpusManifest {
        core: package("core"),
        packages,
    };
    let request = CheckRequest {
        manifest: None,
        inputs,
        store: Path::new(scratch).join("package-store"),
        library: LibraryInput::Sources,
        entry: None,
    };
    // This producer has no shared cache or Foreign link. Its in-request
    // namespace is disjoint from any compiler that consumes its output.
    let identity = CompilerIdentity::new(ContentHash::of_parts(
        "hirsel.closed-evaluator-producer.v1",
        [include_bytes!("evaluator.rs").as_slice()],
    ));
    let product = Driver::new(identity).check(request, &mut Meter::new(false))?;
    if let Some(error) = product.diagnostics.first() {
        return Err(io::Error::other(format!("{error:?}")));
    }
    let mut bytes = Vec::new();
    for root in roots {
        let path = DefPath::from_full(root).unwrap();
        let (module, entry) = product
            .evaluate_code(&path, BuildTarget::Native(Target::X86_64Linux))
            .map_err(|why| io::Error::other(format!("{path}: {why:?}")))?;
        hirsel_core_ir::wf::module(&module)
            .map_err(|why| io::Error::other(format!("{path}: {why}")))?;
        encoding::write_compact_vec(&mut bytes, &(entry, &module))?;
    }
    std::fs::write(output, &bytes)?;
    match (domain, digest) {
        (None, []) => Ok(()),
        (Some(domain), [path]) => {
            std::fs::write(path, ContentHash::of_parts(domain, [&bytes[..]]).0)
        }
        _ => Err(io::Error::other("wrong digest outputs for closed program")),
    }
}
