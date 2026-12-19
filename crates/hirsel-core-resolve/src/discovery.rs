use hirsel_core_ids::PackageId;
pub use hirsel_core_ids::package_input::*;
use hirsel_core_syntax::{Derive, ParseMode, ParseOutput, Symbols, parse_bytes};
use std::path::PathBuf;

pub struct ParsedModule {
    pub module: ModulePath,
    pub file: PathBuf,
    pub parsed: ParseOutput,
}
use crate::{ModuleId, ModulePath, NameIndex};
/// Generated package qualifiers cannot be written in source, so they add no names to the declaring package.
pub fn codec_derive(package: &PackageId, modules: &[String], has_std: bool) -> Option<Derive> {
    let codec = if package.package_is("std", "1") {
        if modules == ["codec"] { "" } else { "codec." }
    } else if has_std {
        "pkg$std$1.codec."
    } else {
        return None;
    };
    let mut path = package.name.clone();
    for m in modules {
        path.push('.');
        path.push_str(m);
    }
    Some(Derive {
        codec: codec.into(),
        package: package.name.clone(),
        path,
    })
}

pub fn parse_module(
    bytes: &[u8],
    mode: ParseMode,
    symbols: &mut Symbols,
    derive: Option<&Derive>,
) -> ParseOutput {
    let _ice = hirsel_core_ids::ice::enter(hirsel_core_ids::ice::Phase::Parse, None);
    let output = parse_bytes(bytes, mode, symbols);
    match derive {
        Some(d) if mode != ParseMode::Foreign => {
            hirsel_core_syntax::derive(output, mode, symbols, d)
        }
        _ => output,
    }
}

pub fn source_mode(source: &ModuleSource) -> ParseMode {
    if source.foreign.is_some() {
        ParseMode::Foreign
    } else if source.signatures {
        ParseMode::Signatures
    } else {
        ParseMode::Source
    }
}

pub fn read_package(
    manifest: &PackageManifest,
    symbols: &mut Symbols,
    has_std: bool,
) -> std::io::Result<Vec<ParsedModule>> {
    intern_package(manifest, symbols);
    manifest
        .sources
        .iter()
        .map(|s| {
            let bytes = s.read()?;
            Ok(ParsedModule {
                module: ModulePath {
                    package: manifest.package.clone(),
                    modules: s.modules.clone(),
                },
                file: s.file.clone(),
                parsed: parse_module(
                    &bytes,
                    source_mode(s),
                    symbols,
                    codec_derive(&manifest.package, &s.modules, has_std).as_ref(),
                ),
            })
        })
        .collect()
}

pub fn intern_package(manifest: &PackageManifest, symbols: &mut Symbols) {
    symbols.intern(&manifest.package.name);
    symbols.intern(short_name(&manifest.package.name));
    symbols.intern(&manifest.package.version);
    for d in &manifest.dependencies {
        symbols.intern(&d.name);
        for alias in manifest.aliases(d) {
            symbols.intern(alias);
        }
        symbols.intern(&d.version);
    }
    if let Some(namespace) = &manifest.namespace {
        for alias in &namespace.test_aliases {
            symbols.intern(alias);
        }
    }
    for s in &manifest.sources {
        for name in &s.modules {
            symbols.intern(name);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnboundDependency {
    pub package: PackageId,
    pub dependency: PackageId,
}
impl std::fmt::Display for UnboundDependency {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "package {}@{} depends on {}@{}, which the inputs do not list",
            self.package.name, self.package.version, self.dependency.name, self.dependency.version
        )
    }
}
impl std::error::Error for UnboundDependency {}
impl From<UnboundDependency> for std::io::Error {
    fn from(refusal: UnboundDependency) -> Self {
        std::io::Error::other(refusal)
    }
}

impl NameIndex {
    /// On refusal the index may be partly extended and must be discarded.
    pub fn add_manifests(
        &mut self,
        manifests: &[PackageManifest],
    ) -> Result<Vec<ModuleId>, UnboundDependency> {
        let packages: Vec<_> = manifests
            .iter()
            .map(|m| {
                self.add_package(
                    self.symbols.find(&m.package.name).unwrap(),
                    self.symbols.find(short_name(&m.package.name)).unwrap(),
                    self.symbols.find(&m.package.version).unwrap(),
                    m.toolchain,
                )
            })
            .collect();
        for (m, &p) in manifests.iter().zip(&packages) {
            self.packages[p.0 as usize].comptime = m.comptime;
            self.packages[p.0 as usize].stated_loops =
                m.namespace.as_ref().is_some_and(|n| n.stated_loops);
            match m.namespace.as_ref().filter(|n| !n.bounds.is_empty()) {
                Some(n) => self.field_bounds.insert(p, n.bounds.clone()),
                None => self.field_bounds.remove(&p),
            };
            let mut deps = Vec::with_capacity(m.dependencies.len());
            for d in &m.dependencies {
                let key = self
                    .symbols
                    .find(&d.name)
                    .zip(self.symbols.find(&d.version))
                    .and_then(|(name, version)| self.package(name, version))
                    .ok_or_else(|| UnboundDependency {
                        package: m.package.clone(),
                        dependency: d.clone(),
                    })?;
                for alias in m.aliases(d) {
                    deps.push((self.symbols.find(alias).unwrap(), key));
                }
            }
            self.set_dependencies(p, deps);
            if let Some(namespace) = &m.namespace {
                self.mark_test_aliases(p, &namespace.test_aliases);
            }
        }
        let source_count = manifests.iter().map(|m| m.sources.len()).sum();
        let mut modules = Vec::with_capacity(source_count);
        let mut path = Vec::new();
        for (m, p) in manifests.iter().zip(packages) {
            for s in &m.sources {
                path.clear();
                path.extend(s.modules.iter().map(|n| self.symbols.find(n).unwrap()));
                let module = self.add_module(p, &path);
                if let Some(containment) = s.foreign {
                    self.mark_foreign_module(module, containment);
                }
                modules.push(module);
            }
        }
        Ok(modules)
    }
    pub fn module(&self, path: &ModulePath) -> Option<ModuleId> {
        let p = self.package(
            self.symbols.find(&path.package.name)?,
            self.symbols.find(&path.package.version)?,
        )?;
        let mut m = self.packages[p.0 as usize].root;
        for name in &path.modules {
            m = self.child(m, self.symbols.find(name)?)?;
        }
        Some(m)
    }
}
