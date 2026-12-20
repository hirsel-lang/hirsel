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

const UNICODE: &str = "hirsel.ai/unicode_text";

// Closed workers whose domain is hirsel.<name, dashed>.v1.
const V1_WORKERS: &str = "ci_oidc git_source graph_delta package_consent compute_descriptor \
    compute_frame compute_map compute_operations compute_signature package_report \
    release_manifest elf_strip archive_object release_partition std_partition \
    std_record_select std_side_select launch_config test_report app_image cache_cli \
    dev_classes dev_history_desk dev_history_image dev_session_plan diagnostic doc_examples \
    docs_library eval_desk_package eval_replay foreign_header foreign_imports \
    foreign_late_load interface_view request_envelope request_output_plan rebind_plan \
    recipe_grants remote_build_plan remote_test_client_plan remote_test_snapshot_plan \
    remote_test_worker_plan environment_plan compiler_flags_plan internal_route sim_boundary \
    test_selection test_session_row sim_flags";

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
                ("syntax_wire", "syntax"),
                ("syntax_copy", "syntax"),
                ("schema", "schema"),
                ("plan", "plan"),
                ("carrier", "plan"),
                ("witness", "witness"),
            ],
            &["core"],
        ),
        modules(
            &sources.join("compiler/hirsel-unicode-text"),
            "hirsel.ai/unicode_text",
            &[
                ("grapheme", "unicode"),
                ("width", "unicode"),
                ("grapheme_tables", "unicode"),
            ],
            &["core"],
        ),
        PackageManifest::directory(&sources.join("core/core"), package("core"), true)?,
    ];
    let (worker, entry);
    let (domain, roots): (Option<&str>, &[&str]) = if program == "evaluator" {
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
            "submission" => "hirsel.guest-submission.v4",
            "module_plan" => "hirsel.module-plan.v2",
            _ if V1_WORKERS.split_whitespace().any(|worker| worker == name) => {
                format!("hirsel.{}.v1", name.replace('_', "-")).leak()
            }
            _ => return Err(io::Error::other("unknown closed program")),
        };
        // The build stages core/std only for workers that import it, so the
        // staged tree is the sole std selector. A staged std without its
        // complete inventory fails in source_std.
        let std = sources.join("core/std");
        let staged = std.try_exists()?;
        if staged {
            packages.push(CheckRequest::source_std(&std)?);
        }
        let deps: &[&str] = match (staged, name) {
            (true, "release_manifest") => &["core", "std", "hirsel.ai/source", UNICODE],
            (true, "test_report") => &["core", "std", UNICODE],
            (true, _) => &["core", "std"],
            (false, "diagnostic") => &["core", "hirsel.ai/source", UNICODE],
            (false, _) => &["core"],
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
