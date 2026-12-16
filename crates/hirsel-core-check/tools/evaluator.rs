//! Closed evaluator package producer. Its only inputs are the fixed library
//! and module inventories staged by the build. No project, manifest resolver,
//! resident worker or shared store participates in this check.
use hirsel_core_check::{CheckRequest, Driver, LibraryInput, Meter, package};
use hirsel_core_ids::{CompilerIdentity, ContentHash, DefPath, encoding};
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

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [sources, output, digest, program, scratch] = args.as_slice() else {
        return Err(io::Error::other(
            "expected staged sources, output, digest, program and work directory",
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
    let (domain, roots): (&str, &[&str]) = if program == "registry" {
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
                &["core", "hirsel.ai/source"],
            ),
        );
        (
            "hirsel.registry-check.v2",
            &["hirsel.ai/registry_check@1/manifest/worker"],
        )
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
            "hirsel.closed-evaluator.v1",
            &[
                "hirsel.ai/guest_eval@1/evaluator/document",
                "hirsel.ai/guest_eval@1/evaluator/rule",
            ],
        )
    } else {
        let name = program.to_str().unwrap_or_default();
        let domain = match name {
            "suggestions" => "hirsel.suggestions.v1",
            "compute_map" => "hirsel.compute-map.v1",
            "package_report" => "hirsel.package-report.v1",
            "release_manifest" => "hirsel.release-manifest.v1",
            "test_report" => "hirsel.test-report.v1",
            "diagnostic" => "hirsel.diagnostic.v1",
            "foreign_header" => "hirsel.foreign-header.v1",
            "interface_view" => "hirsel.interface-view.v1",
            "submission" => "hirsel.guest-submission.v4",
            "module_plan" => "hirsel.module-plan.v2",
            _ => return Err(io::Error::other("unknown closed program")),
        };
        let deps: &[&str] = if matches!(
            name,
            "interface_view"
                | "suggestions"
                | "test_report"
                | "package_report"
                | "release_manifest"
        ) {
            packages.push(CheckRequest::source_std(&sources.join("core/std"))?);
            &["core", "std"]
        } else {
            &["core"]
        };
        packages.insert(
            0,
            modules(
                &sources.join("compiler/hirsel-guest-eval"),
                "hirsel.ai/guest_eval",
                &[(name, name)],
                deps,
            ),
        );
        worker = format!("hirsel.ai/guest_eval@1/{name}/worker");
        entry = [worker.as_str()];
        (domain, &entry)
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
    std::fs::write(digest, ContentHash::of_parts(domain, [&bytes[..]]).0)
}
