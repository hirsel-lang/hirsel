#[cfg(test)]
hirsel_guard::install!();

const FIXTURE_COMPILER: hirsel_core_ids::CompilerIdentity =
    hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([0; 32]));

use hirsel_core_driver::{CheckProduct, CheckRequest, Driver, InstanceLimit, LibraryInput, Meter};
use hirsel_core_ids::DefPath;
use hirsel_core_ids::field_bounds::{BoundEndpoint, FieldBoundDecl};
use hirsel_core_resolve::{Corpus, CorpusManifest, ModuleSource, PackageManifest};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod libraries;
#[cfg(test)]
use libraries::library_id;
use libraries::load_libraries;

pub(crate) const LIMIT: InstanceLimit = InstanceLimit::fixed(1 << 16);

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
#[cfg(test)]
fn core_dir() -> PathBuf {
    repo().join("core/core")
}
pub fn package(name: &str) -> hirsel_core_ids::PackageId {
    hirsel_core_driver::package(name)
}

fn std_manifest() -> PackageManifest {
    let mut manifest = PackageManifest::mapped(
        &repo().join("core/std"),
        package("std"),
        hirsel_config_schema::std_sources(&repo().join("core/std")).unwrap(),
        false,
        vec![],
    );
    manifest.dependencies.push(package("core"));
    manifest
}

pub fn source_manifest(source: &str, path: PathBuf, core: &Path, module: &str) -> CorpusManifest {
    let mut dependencies = vec![package("core")];
    let mut packages = vec![PackageManifest::directory(core, package("core"), true).unwrap()];
    packages[0].toolchain =
        core.canonicalize().unwrap() == repo().join("core/core").canonicalize().unwrap();
    let uses_runner = source.lines().any(|line| line == "// library: runner");
    let uses_std = source.lines().any(|line| line == "// library: std");
    if uses_runner || source.lines().any(|line| line == "// library: store") {
        dependencies.push(package("store"));
    }
    if uses_runner {
        dependencies.push(package("runner"));
    }
    if uses_std {
        dependencies.push(package("std"));
    }
    packages.extend(load_libraries(dependencies.iter().cloned()));
    packages.push(PackageManifest {
        comptime: Default::default(),
        namespace: None,
        package: package("app"),
        dependencies,
        sources: vec![ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file: path,
            modules: vec![module.into()],
            signatures: false,
        }],
        toolchain: false,
    });
    let mut inputs = CorpusManifest {
        core: package("core"),
        packages,
    };
    fixture_packages(source, &mut inputs);
    for (name, dir) in source
        .lines()
        .filter_map(|l| l.strip_prefix("// fixture: package ")?.split_once(' '))
    {
        let id = hirsel_core_ids::PackageId::v1(name);
        let mut library =
            PackageManifest::directory(&repo().join("core").join(dir), id.clone(), false).unwrap();
        library.dependencies.push(package("core"));
        inputs
            .packages
            .iter_mut()
            .find(|p| p.package == package("app"))
            .unwrap()
            .dependencies
            .push(id);
        inputs.packages.push(library);
    }
    inputs
}

#[cfg(test)]
pub(crate) fn case_package(source: &str, name: &str) -> bool {
    name == "app"
        || source
            .lines()
            .filter_map(|l| l.strip_prefix("// fixture: source ")?.split(' ').next())
            .any(|package| package == name)
}

fn fixture_packages(source: &str, inputs: &mut CorpusManifest) {
    let stated_loops = source.lines().any(|l| l == "// fixture: stated_loops");
    let bounds: Vec<_> = source
        .lines()
        .filter_map(|l| l.strip_prefix("// fixture: bound "))
        .map(fixture_bound)
        .collect();
    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    let starts: Vec<(usize, Vec<&str>)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let words = l.trim_end().strip_prefix("// fixture: source ")?;
            Some((i, words.split(' ').collect()))
        })
        .collect();
    if starts.is_empty() && !stated_loops && bounds.is_empty() {
        return;
    }
    let app = inputs.packages.last_mut().unwrap();
    let main = app.sources[0].file.clone();
    let dir = main.parent().unwrap().to_path_buf();
    // Lines outside a section are blank in it, so its numbering is the case's.
    let section = |from: usize, to: usize| -> String {
        (0..lines.len())
            .map(|i| {
                if (from..to).contains(&i) {
                    lines[i]
                } else {
                    "\n"
                }
            })
            .collect()
    };
    let first = starts.first().map_or(lines.len(), |(i, _)| *i);
    std::fs::write(&main, section(0, first)).unwrap();
    app.namespace =
        (stated_loops || !bounds.is_empty()).then(|| hirsel_core_resolve::PackageNamespace {
            stated_loops,
            bounds,
            ..Default::default()
        });
    for (k, (at, words)) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(lines.len(), |(i, _)| *i);
        let (name, module, test) = match words.as_slice() {
            [name, module] => (*name, *module, false),
            [name, module, "test"] => (*name, *module, true),
            _ => panic!("// fixture: source PACKAGE MODULE [test], not {words:?}"),
        };
        let file = dir.join(format!("fixture-{k}.hirsel"));
        let text = section(at + 1, end);
        std::fs::write(&file, &text).unwrap();
        let row = ModuleSource {
            package_path: None,
            foreign: None,
            captured: Some(hirsel_core_resolve::CapturedSource {
                bytes: text.into_bytes().into(),
                name: None,
                on_disk: true,
                test,
            }),
            file,
            modules: vec![module.into()],
            signatures: false,
        };
        let id = package(name);
        if !inputs.packages.iter().any(|p| p.package == id) {
            let app = inputs
                .packages
                .iter_mut()
                .rfind(|p| p.package == package("app"));
            app.unwrap().dependencies.push(id.clone());
            inputs.packages.push(PackageManifest {
                comptime: Default::default(),
                namespace: None,
                package: id.clone(),
                dependencies: vec![package("core")],
                sources: vec![],
                toolchain: false,
            });
        }
        let owner = inputs.packages.iter_mut().find(|p| p.package == id);
        owner.unwrap().sources.push(row);
    }
}

/// One `// fixture: bound` row: `MODULE RECORD FIELD MIN MAX`.
fn fixture_bound(words: &str) -> FieldBoundDecl {
    let endpoint = |w: &str| match w.parse() {
        Ok(v) => BoundEndpoint::Literal(v),
        Err(_) => {
            let (module, name) = w.rsplit_once('.').expect("an endpoint is N or MODULE.NAME");
            BoundEndpoint::Constant {
                module: module.into(),
                name: name.into(),
            }
        }
    };
    let [module, record, field, min, max] = words.split(' ').collect::<Vec<_>>()[..] else {
        panic!("// fixture: bound MODULE RECORD FIELD MIN MAX, not {words:?}");
    };
    FieldBoundDecl::Unsigned {
        module: module.into(),
        record: record.into(),
        field: field.into(),
        min: endpoint(min),
        max: endpoint(max),
    }
}

/// A source request and its immutable products, keeping their private store alive.
/// Native and evaluator laws use the same request and instance collection.
pub struct Checked {
    pub product: Arc<CheckProduct>,
    pub corpus: Corpus,
    _files: tempfile::TempDir,
}
impl Checked {
    pub fn source(source: &str, entry: Option<DefPath>) -> Self {
        Self::source_with_core(source, entry, &repo().join("core/core"))
    }
    pub fn source_with_core(source: &str, entry: Option<DefPath>, core: &Path) -> Self {
        let files = tempfile::tempdir().unwrap();
        let path = files.path().join("main.hirsel");
        std::fs::write(&path, source).unwrap();
        let inputs = source_manifest(source, path, core, "main");
        Self::check(inputs, files, entry)
    }
    /// The core kit with `fixture` appended to core module `module`, as a
    /// `// test-of:` compilation sees it.
    pub fn core_with_fixture(module: &str, fixture: &str) -> Self {
        let files = tempfile::tempdir().unwrap();
        let app = files.path().join("main.hirsel");
        std::fs::write(&app, "").unwrap();
        let mut manifest = source_manifest("", app, &repo().join("core/core"), "main");
        let core = manifest
            .packages
            .iter_mut()
            .find(|p| p.package == package("core"))
            .unwrap();
        assert!(core.sources.iter().any(|s| s.modules == [module]));
        let file = files.path().join(format!("{module}.hirsel"));
        std::fs::write(&file, fixture).unwrap();
        core.sources
            .push(ModuleSource::disk(file, vec![module.into()], false));
        Self::check(manifest, files, None)
    }
    pub fn corpus(corpus: &Corpus) -> Self {
        Self::corpus_with_entry(corpus, None)
    }
    pub fn corpus_with_entry(corpus: &Corpus, entry: Option<DefPath>) -> Self {
        let files = tempfile::tempdir().unwrap();
        let store = files.path().join("store");
        Self::corpus_in_store(corpus, entry, files, store)
    }
    pub fn recheck_corpus(&self, corpus: &Corpus, entry: Option<DefPath>) -> Self {
        let files = tempfile::tempdir().unwrap();
        let store = self._files.path().join("store");
        Self::corpus_in_store(corpus, entry, files, store)
    }
    pub fn source_in_store(source: &str, entry: Option<DefPath>, store: &Path) -> Self {
        let files = tempfile::tempdir().unwrap();
        let path = files.path().join("main.hirsel");
        std::fs::write(&path, source).unwrap();
        let inputs = source_manifest(source, path, &repo().join("core/core"), "main");
        Self::check_in_store(inputs, files, store.to_path_buf(), entry)
    }
    fn corpus_in_store(
        corpus: &Corpus,
        entry: Option<DefPath>,
        files: tempfile::TempDir,
        store: PathBuf,
    ) -> Self {
        let mut inputs = corpus.manifest.clone();
        for (i, source) in corpus.sources.iter().enumerate() {
            let path = files.path().join(format!("source-{i}.hirsel"));
            std::fs::write(&path, &source.text).unwrap();
            let package = inputs
                .packages
                .iter_mut()
                .find(|p| p.package == source.module.package)
                .unwrap();
            let item = package
                .sources
                .iter_mut()
                .find(|s| s.modules == source.module.modules && s.file == source.file)
                .unwrap();
            item.file = path;
            if let Some(captured) = &mut item.captured {
                captured.bytes = source.text.as_bytes().to_vec().into();
            }
        }
        Self::check_in_store(inputs, files, store, entry)
    }
    fn check(inputs: CorpusManifest, files: tempfile::TempDir, entry: Option<DefPath>) -> Self {
        let store = files.path().join("store");
        Self::check_in_store(inputs, files, store, entry)
    }
    fn check_in_store(
        inputs: CorpusManifest,
        files: tempfile::TempDir,
        store: PathBuf,
        entry: Option<DefPath>,
    ) -> Self {
        let corpus = inputs.clone().load().unwrap();
        let product = Driver::new(FIXTURE_COMPILER)
            .check(
                CheckRequest {
                    manifest: None,
                    inputs,
                    store,
                    library: LibraryInput::Sources,
                    entry,
                },
                &mut Meter::new(false),
            )
            .unwrap();
        Self {
            product,
            corpus,
            _files: files,
        }
    }
}

#[cfg(test)]
mod bytes_charge;
#[cfg(test)]
mod cases;
#[cfg(test)]
mod float_simd;
#[cfg(test)]
mod loops;
#[cfg(test)]
mod own_shapes;

#[cfg(test)]
mod residue_soundness;
#[cfg(test)]
mod spec_tests;
#[cfg(test)]
mod std_seed;

pub mod differential;
mod source;
pub use source::{SourceProgram, combine, counted_loops, site_bindings};

#[cfg(test)]
pub(crate) fn checked_inputs(
    index: &hirsel_core_resolve::NameIndex,
    modules: &[hirsel_core_front::ModuleInput],
) -> Checked {
    use std::collections::BTreeMap;
    let files = tempfile::tempdir().unwrap();
    let core = package("core");
    let mut packages = BTreeMap::<_, PackageManifest>::new();
    for (i, module) in modules.iter().enumerate() {
        let path = index.module_path(module.id);
        let file = files.path().join(format!("source-{i:05}.hirsel"));
        std::fs::write(&file, module.syntax.text()).unwrap();
        let package = packages
            .entry(path.package.clone())
            .or_insert_with(|| PackageManifest {
                comptime: Default::default(),
                namespace: None,
                dependencies: if path.package == core {
                    vec![]
                } else {
                    vec![core.clone()]
                },
                package: path.package.clone(),
                sources: vec![],
                toolchain: false,
            });
        package.sources.push(ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file,
            modules: path.modules,
            signatures: path.package == core,
        });
    }
    if !packages.contains_key(&core) {
        packages.insert(
            core.clone(),
            PackageManifest::directory(&repo().join("core/core"), core.clone(), true).unwrap(),
        );
    }
    Checked::check(
        CorpusManifest {
            core,
            packages: packages.into_values().collect(),
        },
        files,
        None,
    )
}

#[cfg(test)]
mod lowering;

#[cfg(test)]
mod core_ops;

#[cfg(test)]
mod maps;

#[cfg(test)]
mod ordered;

#[cfg(test)]
mod slots;

#[cfg(test)]
mod tcp_options;

pub mod wire_socket {
    include!("../tests/support/wire_socket.rs");
}

pub mod wire_net_info {
    include!("../tests/support/wire_net_info.rs");
}

pub mod p3_udp_stamps {
    include!("../tests/support/p3_udp_stamps.rs");
}
