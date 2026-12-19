//! The rule artifacts of the hooked built-in roots
//! (`crates/hirsel-config-schema/rules`). `hirsel builtin-rules` writes them;
//! the config-schema build checks each against the schema and rule bodies.
use std::path::{Path, PathBuf};

use hirsel_config_schema::rules;
use hirsel_core_ids::{CompilerIdentity, DefPath};
use hirsel_core_layout::{BuildTarget, Target};
use hirsel_core_resolve::{CorpusManifest, ModuleSource, PackageManifest};

use crate::{CheckRequest, Driver, LibraryInput, Meter, package};

/// Every built-in image is built for one target, whatever the host: the
/// canonical evaluator runs it with a fixed logical layout.
const TARGET: BuildTarget = BuildTarget::Native(Target::X86_64Linux);

/// The artifact of every hooked built-in root, by its path under `repo`.
pub fn artifacts(
    compiler: CompilerIdentity,
    repo: &Path,
) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let crate_dir = repo.join("crates/hirsel-config-schema");
    let mut out = Vec::new();
    for &(module, roots, with_grants) in rules::MODULES {
        let files = rules::Sources::read(&crate_dir.join("schemas"), module, with_grants)
            .map_err(|e| e.to_string())?;
        let source = files.joined(true);
        for &root in roots {
            let schema = hirsel_data::Descriptor::lower(module, &source, root)
                .map_err(|e| format!("{module}.{root}: {}", e.render(None, source.as_bytes())))?;
            if schema.hooked().is_none() {
                continue;
            }
            let binding = files
                .binding(&schema, hirsel_core_syntax::syntax_digest)
                .map_err(|e| e.to_string())?;
            let witness = compile(compiler, repo, module, root, &files.joined(false))?;
            out.push((
                crate_dir.join(format!("rules/{module}.{root}.witness")),
                rules::artifact(binding, &witness),
            ));
        }
    }
    Ok(out)
}

fn compile(
    compiler: CompilerIdentity,
    repo: &Path,
    module: &str,
    root: &str,
    source: &str,
) -> Result<Vec<u8>, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = dir.path().join("schema.hirsel");
    let ty = match (module, root) {
        ("pkg_v1", "Lock") => "std.lock.Lock",
        _ => root,
    };
    let source = format!(
        "{}\npub fn builtin_witness() -> std.data.Witness[{}] {{ std.data.witness(\"{}\") }}\n",
        source, ty, module
    );
    std::fs::write(&file, source).map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    let request = CheckRequest {
        manifest: None,
        inputs: CorpusManifest {
            core: package("core"),
            packages: vec![
                PackageManifest {
                    comptime: Default::default(),
                    namespace: None,
                    package: package("builtin"),
                    sources: vec![ModuleSource {
                        package_path: None,
                        foreign: None,
                        captured: None,
                        file,
                        modules: vec!["schema".into()],
                        signatures: false,
                    }],
                    dependencies: vec![package("core"), package("std")],
                    toolchain: false,
                },
                PackageManifest::directory(&repo.join("core/core"), package("core"), true)
                    .map_err(io)?,
                CheckRequest::source_std(&repo.join("core/std")).map_err(io)?,
            ],
        },
        store: dir.path().join("store"),
        library: LibraryInput::Sources,
        entry: None,
    };
    let product = Driver::new(compiler)
        .check(request, &mut Meter::new(false))
        .map_err(|e| format!("{module}.{root}: {e:?}"))?;
    if let Some(d) = product.diagnostics.first() {
        return Err(format!("{module}.{root}: {}", d.message));
    }
    let path = DefPath::from_full("builtin@1/schema/builtin_witness").expect("a full path");
    product.witness_artifact(&path, TARGET)
}
