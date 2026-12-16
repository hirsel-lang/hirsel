//! Validate a sealed archive's own objects before any use as a link input.
use crate::code_admission::AdmissionError;
use crate::tool_inputs::{LinkRecipe, system::SystemSymbol};
use hirsel_core_ids::{ContentHash, DefPath, encoding};
use hirsel_core_ir::decode::{Debit, DecodeBudget};
use hirsel_core_ir::release_recipe::{ForeignLeaf, ObjectRef};
use hirsel_core_resolve::ForeignArchiveCapture;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) mod contained;
#[cfg(test)]
mod imports {
    mod tests;
}
#[cfg(test)]
mod macho;

/// The recipe's `Foreign` bindings that carry FFI-1's launch rules: a
/// binding whose pin is a contained module's gives no process authority, so
/// it needs no `--grant` approval and writes no `foreign:` line (FFI-14).
pub fn native_bindings(
    recipe: &hirsel_core_ir::release_recipe::Recipe,
) -> impl Iterator<Item = &hirsel_core_ir::release_recipe::GrantBinding> {
    let contained =
        |pin: ObjectRef| (recipe.foreign_modules.iter()).any(|leaf| leaf.wasm() == Some(pin));
    recipe.launch.grants.iter().filter(move |grant| {
        grant.kind == hirsel_core_ids::launch::GrantKind::Foreign
            && !grant.archive.is_some_and(contained)
    })
}

/// FFI-3: a linked module's archive for `target`, of its `archives`.
pub(crate) fn select<'a>(
    module: &DefPath,
    archives: &'a BTreeMap<String, ForeignArchiveCapture>,
    target: &str,
) -> Result<&'a ForeignArchiveCapture, AdmissionError> {
    archives.get(target).ok_or_else(|| {
        let targets = if archives.is_empty() {
            "none".into()
        } else {
            archives
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        };
        AdmissionError::Refused(format!(
            "FFI-3: {} has no archive for target {target}; its archives are for {targets}",
            module
        ))
    })
}

pub(crate) use hirsel_code_admission::foreign::seal;
use hirsel_code_admission::foreign::{ArchiveInputs, c_name, collision, context, elf_version};

#[derive(Default)]
pub struct LinkArchives {
    inputs: ArchiveInputs,
    audits: BTreeMap<ContentHash, late_load::ArchiveAudit>,
}

pub(crate) struct ForeignDefinitions<'a>(
    pub(crate) hirsel_code_admission::foreign::ForeignDefinitions<'a>,
);

impl LinkArchives {
    pub(super) fn from_checked(
        inputs: ArchiveInputs,
        recipe: &hirsel_core_ir::release_recipe::Recipe,
    ) -> Self {
        let audits = inputs
            .native_pins()
            .map(|pin| {
                (
                    pin,
                    late_load::ArchiveAudit::admitted(&recipe.launch.target, pin),
                )
            })
            .collect();
        Self { inputs, audits }
    }

    pub fn admit(
        &mut self,
        object: ObjectRef,
        leaf: &ForeignLeaf,
        target: &str,
        path: Option<&str>,
        budget: &Debit<'_>,
        bytes: impl FnOnce() -> Result<Vec<u8>, AdmissionError>,
    ) -> Result<(), AdmissionError> {
        self.inputs
            .admit(object, leaf, target, path, budget, bytes)?;
        self.audits
            .entry(object.hash)
            .or_insert_with(|| late_load::ArchiveAudit::admitted(target, object.hash));
        Ok(())
    }

    pub(crate) fn contain(&mut self, pin: ContentHash, binding: ContentHash, artifact: Vec<u8>) {
        self.inputs.contain(pin, binding, artifact);
    }

    pub(crate) fn listed_budget(&self) -> DecodeBudget {
        self.inputs.listed_budget()
    }
    pub(crate) fn system_libraries(&self) -> BTreeSet<&str> {
        self.inputs.system_libraries()
    }
    pub(crate) fn closure_audits(&self) -> impl Iterator<Item = &late_load::ArchiveAudit> {
        self.audits.values()
    }
    pub(crate) fn has_archives(&self) -> bool {
        self.inputs.has_archives()
    }
    pub(crate) fn pins(&self) -> impl Iterator<Item = ContentHash> + '_ {
        self.inputs.pins()
    }
    pub(crate) fn artifact(&self, pin: ContentHash, binding: ContentHash) -> Option<&[u8]> {
        self.inputs.artifact(pin, binding)
    }
    pub(crate) fn definitions(
        &self,
        budget: &Debit<'_>,
    ) -> Result<ForeignDefinitions<'_>, AdmissionError> {
        self.inputs.definitions(budget).map(ForeignDefinitions)
    }
    pub(crate) fn read_archives(&self) -> std::io::Result<Vec<(String, Vec<u8>)>> {
        self.inputs.read_archives()
    }

    pub(crate) fn link_recipe<'a>(
        &self,
        compiler: hirsel_core_ids::CompilerIdentity,
        recipe: &'a crate::tool_inputs::LinkRecipe,
        runtime: ContentHash,
        output: hirsel_core_layout::OutputKind,
    ) -> &'a crate::tool_inputs::LinkRecipe {
        if output == hirsel_core_layout::OutputKind::StaticLibrary
            || self.require_place_p3(compiler, recipe, runtime).is_err()
        {
            recipe.native_foreign.as_deref().unwrap_or(recipe)
        } else {
            recipe
        }
    }

    /// Check the actual generated inputs, the files `inputs` and the object
    /// bytes `members` the link bundles, then give LLD only the sealed
    /// descriptors. The owner lives across LLD's invocation.
    pub fn append_link_inputs(
        &self,
        inputs: &mut Vec<PathBuf>,
        members: &[crate::native::link_input::Member],
        runtime: &Path,
        recipe: &crate::tool_inputs::LinkRecipe,
    ) -> Result<(), AdmissionError> {
        if !self.inputs.has_archives() {
            return Ok(());
        }
        let mut symbols = self.definitions(&self.listed_budget().debit())?;
        symbols.check_tool_inputs(runtime, recipe)?;
        for input in inputs.iter() {
            symbols.check_link_input(&std::fs::read(input)?, "the generated code")?;
        }
        for member in members {
            symbols.check_link_input(member, "the generated code")?;
        }
        symbols.check_imports(recipe)?;
        self.inputs.append_paths(inputs)?;
        Ok(())
    }
}

pub(crate) fn recipe_binaries(
    recipe: &crate::tool_inputs::LinkRecipe,
    macho: bool,
) -> std::io::Result<Vec<PathBuf>> {
    Ok(if macho {
        recipe.binaries.clone()
    } else {
        hirsel_native_link::link_closure::closure(
            &recipe.args,
            crate::tool_inputs::INPUT_MARKER,
            true,
        )?
        .binaries
    })
}

impl ForeignDefinitions<'_> {
    pub(crate) fn check_tool_inputs(
        &mut self,
        runtime: &Path,
        recipe: &LinkRecipe,
    ) -> Result<(), AdmissionError> {
        if self.0.rows.is_empty() {
            return Ok(());
        }
        self.check_link_input(&std::fs::read(runtime)?, "the runtime")?;
        for input in recipe_binaries(recipe, self.0.macho)? {
            self.check_input(
                &std::fs::read(&input)?,
                &format!("link input {}", input.display()),
                false,
            )?;
        }
        for (library, symbols) in self.system_lists(recipe) {
            for name in symbols.keys() {
                let (name, _) = elf_version(name.as_bytes(), self.0.macho);
                if let Some(&archive) = self.0.defined.get(name) {
                    return Err(collision(
                        name,
                        archive,
                        &format!("link input {library}"),
                        self.0.macho,
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn check_link_input(
        &mut self,
        bytes: &[u8],
        label: &str,
    ) -> Result<(), AdmissionError> {
        self.check_input(bytes, label, true)
    }

    fn check_input(
        &mut self,
        bytes: &[u8],
        label: &str,
        resolve_imports: bool,
    ) -> Result<(), AdmissionError> {
        hirsel_native_link::input_definitions(bytes, &mut |name| {
            let (base, _) = elf_version(name, self.0.macho);
            if let Some(&archive) = self.0.defined.get(base) {
                return Err(collision(base, archive, label, self.0.macho));
            }
            if resolve_imports {
                self.0.unresolved.remove(name);
            }
            Ok(())
        })
        .ok_or_else(|| {
            AdmissionError::Refused(format!("FFI-3: cannot read symbol definitions of {label}"))
        })?
    }

    fn system_lists<'a>(
        &self,
        recipe: &'a LinkRecipe,
    ) -> impl Iterator<Item = (&'a str, &'a BTreeMap<String, SystemSymbol>)> {
        let base = if self.0.macho { "libSystem" } else { "glibc" };
        let base_symbols: &BTreeMap<_, _> = &recipe.system.base;
        std::iter::once((base, base_symbols)).chain(
            recipe
                .system
                .libraries
                .iter()
                .map(|(name, library)| (name.as_str(), &library.symbols)),
        )
    }

    pub(crate) fn check_imports(&self, recipe: &LinkRecipe) -> Result<(), AdmissionError> {
        let mut symbols = BTreeMap::new();
        let mut archives = Vec::new();
        for &(archive, origin, system) in &self.0.rows {
            let label = context(origin.object, origin.module, &recipe.target, origin.path);
            let mut members = Vec::new();
            for member in &archive.members {
                let mut imports = Vec::new();
                for import in &member.imports {
                    if self.0.unresolved.contains(import.name.as_slice()) {
                        let (base, version) = elf_version(&import.name, self.0.macho);
                        symbols.entry(base).or_insert_with(Vec::new);
                        imports.push((base, c_name(base, self.0.macho), version, import.kind));
                    }
                }
                members.push((&member.name, imports));
            }
            archives.push((label, system, members));
        }
        // Keep every spelling and owner of a requested base in system-list order.
        for (index, (library, entries)) in self.system_lists(recipe).enumerate() {
            for (name, entry) in entries {
                let (base, spelling) = elf_version(name.as_bytes(), self.0.macho);
                if let Some(rows) = symbols.get_mut(base) {
                    rows.push((index == 0, library, spelling, entry));
                }
            }
        }
        let reply = hirsel_core_eval::validate::run_program(
            "hirsel.foreign-imports.v1",
            include_bytes!(concat!("../foreign-imports.", "ir")),
            include_bytes!(concat!("../foreign-imports.", "digest")),
            encoding::encode_fixed(&(symbols, archives))?,
        )
        .map_err(AdmissionError::Refused)?;
        match reply.as_slice() {
            [0] => Ok(()),
            _ => Err(AdmissionError::Refused(
                String::from_utf8_lossy(&reply).into_owned(),
            )),
        }
    }
}

pub mod late_load {
    use crate::code_admission::AdmissionError;
    use crate::installation::{Flavour, Installed};
    use hirsel_core_ids::{CompilerIdentity, ContentHash, encoding, hex::decode_lower_32};
    use hirsel_core_ir::release_recipe::Recipe;
    use serde::{Deserialize, Serialize, de::DeserializeOwned};

    pub(crate) use crate::tool_inputs::link_closure;

    #[derive(Clone, Debug, Deserialize, Serialize)]
    struct Review {
        archive: String,
        target: String,
        direct_loads: Vec<String>,
        transitive_loads: Vec<String>,
        indirect_loads: Vec<String>,
        executable_allocations: Vec<String>,
    }

    #[derive(Clone, Debug, Serialize)]
    pub struct ArchiveAudit {
        archive: ContentHash,
        target: String,
        review: Option<Review>,
    }

    #[derive(Deserialize)]
    enum ReplyError {
        Refused(String),
        Binding(String),
    }

    impl From<ReplyError> for AdmissionError {
        fn from(error: ReplyError) -> Self {
            match error {
                ReplyError::Refused(msg) => Self::Refused(msg),
                ReplyError::Binding(msg) if msg == "missing native archive target" => {
                    Self::Binding("missing native archive target")
                }
                ReplyError::Binding(msg) => Self::Refused(msg),
            }
        }
    }

    fn eval<T: DeserializeOwned>(request: &impl Serialize) -> T {
        let reply = hirsel_core_eval::validate::run_program(
            "hirsel.foreign-late-load.v1",
            include_bytes!(concat!("../foreign-late-load.", "ir")),
            include_bytes!(concat!("../foreign-late-load.", "digest")),
            encoding::encode_fixed(request).expect("late-load request encodes"),
        )
        .expect("sealed late-load worker succeeds");
        encoding::read_fixed(&reply).expect("sealed late-load reply decodes")
    }

    impl ArchiveAudit {
        pub(super) fn admitted(target: &str, archive: ContentHash) -> Self {
            Self {
                review: eval(&(0u8, target, archive.to_string())),
                target: target.to_owned(),
                archive,
            }
        }

        pub fn require_p3(
            &self,
            compiler: CompilerIdentity,
            closure: ContentHash,
        ) -> Result<(), AdmissionError> {
            let reviewed = compiler.reviewed_x86_closure().map(|h| h.to_string());
            let reply: Result<(), ReplyError> = eval(&(
                1u8,
                &self.target,
                self.archive.to_string(),
                reviewed,
                closure.to_string(),
            ));
            reply.map_err(Into::into)
        }
    }

    pub fn selected(recipe: &Recipe) -> Result<Option<ArchiveAudit>, AdmissionError> {
        let system: Vec<&str> =
            crate::tool_inputs::system::declared(&recipe.launch.target, &recipe.foreign_modules)
                .into_iter()
                .collect();
        let leaves: Vec<Option<String>> = recipe
            .foreign_modules
            .iter()
            .filter(|leaf| leaf.wasm().is_none())
            .map(|leaf| {
                leaf.targets()
                    .iter()
                    .find(|row| row.target == recipe.launch.target)
                    .map(|row| row.archive.hash.to_string())
            })
            .collect();
        let reply: Result<Option<Review>, ReplyError> =
            eval(&(2u8, &recipe.launch.target, system, leaves));
        Ok(reply?.map(|review| ArchiveAudit {
            archive: ContentHash(decode_lower_32(&review.archive).expect("reviewed archive hash")),
            target: review.target.clone(),
            review: Some(review),
        }))
    }

    impl super::LinkArchives {
        pub(crate) fn require_place_p3(
            &self,
            compiler: CompilerIdentity,
            recipe: &crate::tool_inputs::LinkRecipe,
            runtime: ContentHash,
        ) -> Result<(), AdmissionError> {
            let archives: Vec<(&str, String)> = self
                .closure_audits()
                .map(|a| (a.target.as_str(), a.archive.to_string()))
                .collect();
            let reviewed = compiler.reviewed_x86_closure().map(|h| h.to_string());
            let closure = link_closure(recipe.identity, runtime).to_string();
            let reply: Result<(), ReplyError> = eval(&(
                3u8,
                &recipe.target,
                self.has_archives(),
                archives,
                reviewed,
                closure,
            ));
            reply.map_err(Into::into)
        }
    }

    pub(crate) fn require_installed_p3(
        compiler: CompilerIdentity,
        recipe: &Recipe,
        recording: bool,
    ) -> Result<(), AdmissionError> {
        let Some(audit) = selected(recipe)? else {
            return Ok(());
        };
        let missing = || {
            AdmissionError::Refused(format!(
                "FFI-3: P3 refuses native archive sha256 {} for {}: the launcher has no qualified installed link closure",
                audit.archive, audit.target
            ))
        };
        let executable = hirsel_host_tools::compiler_executable()?;
        let installed = Installed::discover(&executable)?.ok_or_else(missing)?;
        let flavour = Flavour {
            record: recording,
            ..Flavour::PLAIN
        };
        let runtime = installed
            .runtime(&audit.target, flavour)
            .ok_or_else(missing)?;
        let link = installed.link(&audit.target).ok_or_else(missing)?;
        let (tools, recipe) = crate::tool_inputs::toolchain_for_runtime(
            &crate::native::Link::Installed(link),
            &audit.target,
            &runtime,
            installed.registered_runtime_digest(&audit.target, flavour)?,
        )?;
        audit.require_p3(compiler, link_closure(recipe.identity, tools.runtime))
    }

    pub fn require_stored_p3(
        compiler: CompilerIdentity,
        recipe: &Recipe,
        closure: ContentHash,
    ) -> Result<(), AdmissionError> {
        if let Some(audit) = selected(recipe)? {
            audit.require_p3(compiler, closure)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn reviewed_pins(target: &str) -> Vec<String> {
        eval(&(4u8, target))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use hirsel_core_ids::DefPath;
        use hirsel_core_ir::release_recipe::{
            Backend, ForeignCode, ForeignLeaf, ForeignTarget, Launch, ObjectRef,
        };

        #[test]
        fn sealed_late_load_admits_reviewed_pin_and_refuses_unqualified() {
            let x86 = "x86_64-unknown-linux-gnu";
            let pins = reviewed_pins(x86);
            assert_eq!(pins.len(), 2);
            assert!(reviewed_pins("aarch64-apple-darwin").is_empty());

            let pin1 = ContentHash(decode_lower_32(&pins[0]).unwrap());
            let pin2 = ContentHash(decode_lower_32(&pins[1]).unwrap());
            let audit = ArchiveAudit::admitted(x86, pin1);
            let value = serde_json::to_value(&audit).unwrap();
            assert_eq!(value["review"]["archive"], pins[0]);
            assert_eq!(value["review"]["target"], x86);

            let closure = ContentHash([7u8; 32]);
            let compiler = CompilerIdentity::new(ContentHash([1u8; 32])).reviewing(Some(closure));
            audit.require_p3(compiler, closure).unwrap();
            let err = audit
                .require_p3(compiler, ContentHash([8u8; 32]))
                .unwrap_err()
                .to_string();
            assert!(err.contains("the selected link closure is unqualified"));

            let unknown = ArchiveAudit::admitted(x86, ContentHash([0u8; 32]));
            let err = unknown
                .require_p3(compiler, closure)
                .unwrap_err()
                .to_string();
            assert!(err.contains("no qualified late-load closure audit"));

            let leaf = |hash: ContentHash, system: Vec<String>| ForeignLeaf {
                module: DefPath::from_full("test@1/native").unwrap(),
                symbols: "t_".into(),
                code: ForeignCode::Native {
                    thread: hirsel_core_ids::ForeignThread::Any,
                    targets: vec![ForeignTarget {
                        target: x86.into(),
                        archive: ObjectRef { hash, len: 16 },
                        system,
                    }],
                },
                functions: vec![],
            };
            let recipe_with = |target: &str, leaves: Vec<ForeignLeaf>| Recipe {
                exports: vec![],
                groups: vec![],
                inline_groups: vec![],
                packs: vec![],
                bodies: vec![],
                sources: vec![],
                values: vec![],
                foreign_modules: leaves,
                foreign_archives: vec![],
                root_reaches_native: false,
                opaque_spawns: vec![],
                toolchain: vec![],
                prepared: vec![],
                launch: Launch {
                    backend: Backend::Cranelift,
                    target: target.into(),
                    root_limit: 0,
                    n_place: 0,
                    unit: false,
                    exit_status: false,
                    accepts_place_links: false,
                    sizing: None,
                    grants: vec![],
                },
            };

            let picked = selected(&recipe_with(x86, vec![leaf(pin1, vec![])]))
                .unwrap()
                .unwrap();
            assert_eq!(picked.archive, pin1);
            require_stored_p3(
                compiler,
                &recipe_with(x86, vec![leaf(pin1, vec![])]),
                closure,
            )
            .unwrap();

            assert!(
                selected(&recipe_with(
                    "aarch64-apple-darwin",
                    vec![leaf(pin1, vec!["CoreFoundation".into()])]
                ))
                .unwrap()
                .is_none()
            );

            let sys_err = selected(&recipe_with(x86, vec![leaf(pin1, vec!["vulkan".into()])]))
                .unwrap_err()
                .to_string();
            assert!(sys_err.contains("declares system library vulkan"));

            let comb_err = selected(&recipe_with(
                x86,
                vec![leaf(pin1, vec![]), leaf(pin2, vec![])],
            ))
            .unwrap_err()
            .to_string();
            assert!(comb_err.contains("the combined archive set is unqualified"));
        }
    }
}
