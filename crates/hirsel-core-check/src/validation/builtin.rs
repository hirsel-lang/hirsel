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

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_syntax::syntax_digest;
    use hirsel_data::{Descriptor, Limits};
    use std::fs;

    fn package_inputs() -> (rules::Sources, PathBuf) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hirsel-config-schema");
        (
            rules::Sources::read(&base.join("schemas"), "pkg_v1", true).unwrap(),
            base.join("rules/pkg_v1.Package.witness"),
        )
    }

    fn package(files: &rules::Sources, path: &Path) -> Result<Descriptor, String> {
        let schema = Descriptor::lower("pkg_v1", &files.joined(true), "Package").unwrap();
        let image = files.witness(&schema, path, syntax_digest)?;
        Ok(Descriptor::validated(&image).unwrap())
    }

    #[test]
    fn builtin_validation_survives_formatting_in_every_part() {
        hirsel_core_eval::validate::install();
        let (files, path) = package_inputs();
        let check = |schema: &Descriptor| {
            let read = |description: &str| {
                let text = format!(
                    r#"pkg_v1.Package(name:"local/pkg", version:"1.0.0", charge:ChargeV1, sources:[], dependencies:[], description:Some("{description}"))"#
                );
                hirsel_data::decode(text.as_bytes(), &[schema], Limits::default())
                    .map(|doc| doc.value)
            };
            assert_eq!(read("valid").unwrap()["name"], "local/pkg");
            assert_eq!(
                read("").unwrap_err().issues[0].message,
                "description is not a nonempty single line"
            );
        };
        for part in [
            "pkg_v1.hirsel",
            rules::LOCK_SCHEMA,
            "../../../core/programs/runner/edge-policy-schema.hirsel",
            "grants.hirsel",
        ] {
            let mut changed = files.clone();
            let (_, text) = changed.0.iter_mut().find(|(name, _)| name == part).unwrap();
            text.insert_str(text.find("type ").unwrap() + 4, "    ");
            text.push_str("\n// trailing comment");
            check(&package(&changed, &path).unwrap());
        }
    }

    #[test]
    fn stale_builtin_validation_refuses_fields_rules_and_helpers() {
        for (before, after) in [
            ("description: Option[String]", "description: Option[Bytes]"),
            ("list.len(topics) > 5", "list.len(topics) > 6"),
            ("list.len(raw) > 24", "list.len(raw) > 23"),
            ("duplicate lock entry", "duplicate  lock entry"),
            ("requests: u64,", "requests: u32,"),
            ("Cores(u32)", "Cores(u64)"),
        ] {
            let (mut files, path) = package_inputs();
            let (_, text) = files
                .0
                .iter_mut()
                .find(|(_, text)| text.contains(before))
                .unwrap();
            *text = text.replacen(before, after, 1);
            assert_eq!(
                package(&files, &path).unwrap_err(),
                format!(
                    "{}: stale schema or validation rules; run `hirsel builtin-rules`",
                    path.display()
                ),
                "{before}"
            );
        }
    }

    #[test]
    fn builtin_validation_refuses_missing_swapped_or_damaged_images() {
        let (files, shipped) = package_inputs();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pkg_v1.Package.witness");
        let err = package(&files, &path).unwrap_err();
        assert!(
            err.contains("pkg_v1.Package.witness") && err.contains("hirsel builtin-rules"),
            "{err}"
        );
        let mut bytes = fs::read(&shipped).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&path, bytes).unwrap();
        assert_eq!(
            package(&files, &path).unwrap_err(),
            format!(
                "{}: witness checksum mismatch; run `hirsel builtin-rules`",
                path.display()
            )
        );
        let other = shipped.with_file_name("pkg_v1.Lock.witness");
        let lock = Descriptor::lower("pkg_v1", &files.joined(true), "Lock").unwrap();
        let wrong = files.witness(&lock, &other, syntax_digest).unwrap();
        let package_schema = Descriptor::lower("pkg_v1", &files.joined(true), "Package").unwrap();
        let binding = files.binding(&package_schema, syntax_digest).unwrap();
        fs::write(&path, rules::artifact(binding, &wrong)).unwrap();
        assert_eq!(
            package(&files, &path).unwrap_err(),
            format!(
                "{}: witness describes a different schema; run `hirsel builtin-rules`",
                path.display()
            )
        );
    }

    #[test]
    fn shipped_builtin_rules_are_current() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let artifacts = super::artifacts(hirsel_compiler_id::IDENTITY, &repo).unwrap();
        for (path, bytes) in artifacts {
            let shipped = std::fs::read(&path).unwrap_or_default();
            assert!(
                shipped == bytes,
                "{} is stale; run `hirsel builtin-rules`",
                path.display()
            );
        }
    }
}
