//! Install-time Core verification of canonical library bodies and their
//! fixed constants.
use super::*;
use crate::code_admission::{AdmissionError, ObjectKind};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::prepared::{
    GroupRow, Member, MemberRow, PreparedIndex, Supplier, digest, load_index, path,
};
use hirsel_core_ids::PackageId;
use hirsel_core_ir::{FuncId, Identity};
use hirsel_core_ir::{decode::Debit, normal};
use std::collections::BTreeMap;
use std::sync::Arc;
mod contracts;
mod member;
pub(crate) use member::Bound;

/// The packages of an image with whether the toolchain supplies each.
pub(crate) fn prepared_suppliers(
    directory: &hirsel_core_check::image::ImageDirectory,
) -> Vec<Supplier> {
    (directory.inputs.packages.iter())
        .map(|package| Supplier {
            package: package.package.clone(),
            toolchain: package.toolchain,
        })
        .collect()
}

struct PreparedBody {
    code: Option<Arc<[u8]>>,
    code_len: u64,
    annex: ContentHash,
    annex_len: u64,
    supplier: PackageId,
    member: Member,
}

pub(crate) struct PreparedLibrary {
    compiler: ContentHash,
    image: ContentHash,
    target: String,
    suppliers: Vec<Supplier>,
    store: Option<CodeStore>,
    bodies: BTreeMap<ContentHash, PreparedBody>,
    annexes: BTreeMap<ContentHash, Option<Vec<u8>>>,
    contracts: BTreeMap<Identity, contracts::Contract>,
}

impl PreparedLibrary {
    pub(crate) fn new(
        compiler: ContentHash,
        image: ContentHash,
        target: &str,
        suppliers: Vec<Supplier>,
    ) -> Self {
        Self {
            compiler,
            image,
            target: target.to_owned(),
            suppliers,
            store: None,
            bodies: BTreeMap::new(),
            annexes: BTreeMap::new(),
            contracts: BTreeMap::new(),
        }
    }

    /// Stream verified body and annex objects directly into `root`'s prepared
    /// object store during verification so large library walks do not retain
    /// every verified blob in memory until [`Self::publish`].
    pub(crate) fn with_store(
        compiler: ContentHash,
        image: ContentHash,
        target: &str,
        suppliers: Vec<Supplier>,
        root: &Path,
    ) -> Self {
        Self {
            store: Some(object_store(root)),
            ..Self::new(compiler, image, target, suppliers)
        }
    }

    /// Verify one canonical body under the constant values its instance
    /// binds. A body with a constant left to the application stays out of
    /// the library.
    pub(crate) fn verify_unit(
        &mut self,
        code: &Arc<[u8]>,
        annex: Vec<u8>,
        bound: Bound<'_>,
    ) -> Result<(), AdmissionError> {
        let limits = crate::code_admission::limits::local_budget();
        let budget = limits.debit();
        let mut decoded = normal::decode(code, &budget)?;
        let Some(fixed) = member::fixed(&decoded, &bound) else {
            return Ok(());
        };
        let hash = ObjectKind::Body.hash(code);
        let identity = decoded.identity(FuncId(0), &budget)?;
        let contract = contracts::Contract::read(&mut decoded, hash, &budget, &bound)?;
        let verified_annex = normal::Annex::decode(&annex, &decoded.module, &budget)?;
        let abi = normal::MemberAbi::from_decoded(
            &decoded,
            &verified_annex,
            identity.clone(),
            contract.signature,
            contract.slots.clone(),
        );
        let used = (limits.used_members(), limits.used_slots());
        let member = member::record(
            &mut decoded,
            &verified_annex,
            &abi,
            &fixed,
            &self.target,
            used,
        )?;
        let annex_hash = ObjectKind::Annex.hash(&annex);
        let annex_len = annex.len() as u64;
        let code_len = code.len() as u64;
        let supplier = identity.definition.0.package.clone();
        self.contracts.insert(identity, contract);
        let code = match &self.store {
            Some(store) => {
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    self.annexes.entry(annex_hash)
                {
                    install_file(&annex, &store.path(ObjectKind::Annex, annex_hash), 0o444)
                        .map_err(AdmissionError::Io)?;
                    entry.insert(None);
                }
                if !self.bodies.contains_key(&hash) {
                    install_file(code, &store.path(ObjectKind::Body, hash), 0o444)
                        .map_err(AdmissionError::Io)?;
                }
                None
            }
            None => {
                self.annexes.entry(annex_hash).or_insert(Some(annex));
                Some(code.clone())
            }
        };
        self.bodies.insert(
            hash,
            PreparedBody {
                code,
                code_len,
                annex: annex_hash,
                annex_len,
                supplier,
                member,
            },
        );
        Ok(())
    }

    pub(super) fn publish(&self, root: &Path) -> io::Result<ContentHash> {
        let store = object_store(root);
        let groups = contracts::groups(&self.contracts)?;
        for (hash, bytes) in &groups.objects {
            install_file(bytes, &store.path(ObjectKind::Group, *hash), 0o444)?;
        }
        for (&hash, annex) in &self.annexes {
            if let Some(annex) = annex {
                install_file(annex, &store.path(ObjectKind::Annex, hash), 0o444)?;
            }
        }
        let ordinals: BTreeMap<_, _> = self
            .bodies
            .keys()
            .enumerate()
            .map(|(i, h)| (*h, i))
            .collect();
        let mut members = Vec::with_capacity(self.bodies.len());
        for (&body, unit) in &self.bodies {
            if let Some(code) = &unit.code {
                install_file(code, &store.path(ObjectKind::Body, body), 0o444)?;
            }
            let mut record = unit.member.clone();
            record.bindings = groups.bindings(body, &ordinals);
            members.push(MemberRow {
                body,
                body_len: unit.code_len,
                annex: unit.annex,
                annex_len: unit.annex_len,
                supplier: Some(&unit.supplier),
                record,
            });
        }
        let rows: Vec<GroupRow> = groups.rows()?;
        let bytes = hirsel_code_admission::prepared::encode(
            self.image,
            self.compiler,
            &self.target,
            &self.suppliers,
            members,
            rows,
        )?;
        let digest = digest(self.compiler, &self.target, &bytes);
        install_file(&bytes, &path(root, digest), 0o444)?;
        Ok(digest)
    }
}

fn object_store(root: &Path) -> CodeStore {
    CodeStore::new(hirsel_pkg::installed::prepared_directory(root).join("objects"))
}

/// One or more installed prepared libraries resolved for an admission attempt.
/// All prepared packages in an installation share `objects: CodeStore`.
pub(crate) struct PreparedObjects {
    pub(crate) libraries: Vec<PreparedIndex>,
    pub(crate) objects: CodeStore,
}

impl PreparedObjects {
    pub(crate) fn contains(&self, kind: ObjectKind, hash: ContentHash) -> bool {
        self.libraries
            .iter()
            .any(|library| library.contains(kind, hash))
    }
}

impl Installed {
    pub(crate) fn prepared_digest(&self, target: &str, image: ContentHash) -> Option<ContentHash> {
        self.registration
            .prepared
            .get(target)
            .into_iter()
            .flatten()
            .find(|s| s.image == image)
            .map(|selection| selection.record)
    }

    pub(crate) fn prepared_digests(&self, target: &str) -> Vec<(ContentHash, ContentHash)> {
        self.registration
            .prepared
            .get(target)
            .into_iter()
            .flatten()
            .map(|selection| (selection.image, selection.record))
            .collect()
    }

    pub(crate) fn prepared_objects(
        &self,
        compiler: hirsel_core_ids::CompilerIdentity,
        target: &str,
        expected: ContentHash,
        budget: &Debit<'_>,
    ) -> Result<PreparedObjects, AdmissionError> {
        self.prepared_objects_multi(compiler, target, &[expected], budget)
    }

    /// The prepared library `expected` as a publication's coverage reads it.
    /// A dev worker loads and checks each version of its index file once
    /// (`working_sets::PREPARED_COVERAGE`); admission loads it on every
    /// request ([`Self::prepared_objects`]).
    pub(crate) fn prepared_coverage(
        &self,
        compiler: hirsel_core_ids::CompilerIdentity,
        target: &str,
        expected: ContentHash,
    ) -> Result<Arc<PreparedObjects>, AdmissionError> {
        let image = self
            .registration
            .prepared
            .get(target)
            .into_iter()
            .flatten()
            .find(|selection| selection.record == expected)
            .map(|selection| selection.image);
        // The index's digest covers every byte, so one file version under
        // one registration row checks the same way each time.
        let key = std::fs::metadata(path(&self.root, expected))
            .ok()
            .map(|metadata| PreparedKey {
                root: self.root.clone(),
                compiler: compiler.0,
                target: target.to_owned(),
                record: expected,
                image,
                file: crate::store::hpack::verified::FileId::of(&metadata),
            });
        PREPARED_COVERAGE.get_or(key, || {
            let budget = crate::code_admission::limits::local_budget();
            self.prepared_objects(compiler, target, expected, &budget.debit())
                .map(Arc::new)
        })
    }

    pub(crate) fn prepared_objects_multi(
        &self,
        compiler: hirsel_core_ids::CompilerIdentity,
        target: &str,
        expected: &[ContentHash],
        budget: &Debit<'_>,
    ) -> Result<PreparedObjects, AdmissionError> {
        let mut libraries = Vec::new();
        budget.reserve(&mut libraries, expected.len())?;
        for &digest in expected {
            libraries.push(self.load_prepared_index(compiler, target, digest, budget)?);
        }
        Ok(PreparedObjects {
            libraries,
            objects: object_store(&self.root),
        })
    }

    fn load_prepared_index(
        &self,
        compiler: hirsel_core_ids::CompilerIdentity,
        target: &str,
        expected: ContentHash,
        budget: &Debit<'_>,
    ) -> Result<PreparedIndex, AdmissionError> {
        load_index(
            &self.root,
            &self.registration,
            compiler,
            target,
            expected,
            budget,
        )
    }
}

/// Prepared library indexes kept: an installation registers one per image
/// a target ships.
const PREPARED_COVERAGE_CAP: usize = 8;

/// What names one installed prepared library index as a publication reads it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct PreparedKey {
    pub(crate) root: PathBuf,
    pub(crate) compiler: ContentHash,
    pub(crate) target: String,
    pub(crate) record: ContentHash,
    pub(crate) image: Option<ContentHash>,
    pub(crate) file: crate::store::hpack::verified::FileId,
}

/// The installed prepared libraries a publication's coverage reads, checked
/// once per version of each index file.
pub(crate) static PREPARED_COVERAGE: crate::working_sets::Memo<
    PreparedKey,
    Arc<crate::installation::prepared::PreparedObjects>,
> = crate::working_sets::Memo::for_dev()
    .capped(PREPARED_COVERAGE_CAP)
    .shed(crate::working_sets::Shed::HEAVY_BUILD);

#[test]
fn std_prebuild_emits_cursor_recipe_without_authorizing_the_installed_body() {
    use crate::{CheckRequest, CorpusManifest, DefPath, Driver, LibraryInput, Store};
    use hirsel_compiler_id::IDENTITY as COMPILER;
    use hirsel_core_ir::paired_work;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut meter = Meter::new(false);
    let image = PackageProduct::bundled_std(COMPILER, root, &mut meter)
        .unwrap()
        .image;
    let request = CheckRequest {
        manifest: None,
        inputs: CorpusManifest {
            core: image.directory().unwrap().inputs.core.clone(),
            packages: vec![],
        },
        store: root.join("request"),
        library: LibraryInput::Image(image.clone()),
        entry: None,
    };
    let checked = Driver::new(COMPILER).check(request, &mut meter).unwrap();
    let options =
        crate::test_fixtures::native_options(COMPILER, crate::native::Backend::Cranelift, root);
    let library = Store::cas_artifact(&root.join("objects")).unwrap();
    let verify = Identity::plain(DefPath::from_full("core@1/ed25519/verify").unwrap());
    let build = || {
        checked
            .prepare_fixed_library(&image, &options, &library, vec![verify.clone()])
            .unwrap()
    };
    let (cold, prepared) = build();
    assert_eq!(cold.recipe_compiled, 1, "{cold:?}");
    prepared.publish(root).unwrap();
    let hash = *prepared.bodies.keys().next().unwrap();
    let bytes = std::fs::read(object_store(root).path(ObjectKind::Body, hash)).unwrap();
    let module = normal::assembly_module(&bytes);
    let body = module.functions[0].body.as_ref().unwrap();
    assert_eq!(
        paired_work::plan(&module, body, &[], false).err(),
        Some("untrusted core work cursor")
    );
    let (warm, _) = build();
    assert_eq!(warm.instances, 1, "{warm:?}");
    assert_eq!(warm.recipe_compiled, 0, "{warm:?}");
}

#[test]
fn rebuilding_a_stale_library_keeps_entry_parameters_on_the_body_path() {
    use super::prepared_laws::{UNBOUND, app_supply, verify};
    use crate::test_fixtures::admission::{Fixture, TARGET};
    use hirsel_code_admission::prepared::{PreparedEvidence, encode};
    use hirsel_compiler_id::IDENTITY as COMPILER;

    let prefix = tempfile::tempdir().unwrap();
    let root = prefix.path();
    let image = ContentHash::of_bytes(b"checked image");
    // With no member rows the layout is also valid under the old format.
    let mut stale = encode(image, COMPILER.0, TARGET, &[], vec![], vec![]).unwrap();
    stale[..4].copy_from_slice(&7u32.to_le_bytes());
    let old = ContentHash::of_parts(
        "hirsel.prepared-library.v7",
        [COMPILER.0.0.as_slice(), TARGET.as_bytes(), stale.as_slice()],
    );
    std::fs::create_dir_all(hirsel_pkg::installed::prepared_directory(root)).unwrap();
    let read = |key| {
        let budget = crate::code_admission::limits::local_budget();
        PreparedIndex::read(
            &path(root, key),
            COMPILER.0,
            TARGET,
            key,
            image,
            &budget.debit(),
        )
    };
    std::fs::write(path(root, old), &stale).unwrap();
    assert!(matches!(
        read(old),
        Err(AdmissionError::Binding("prepared library digest"))
    ));
    let resealed = digest(COMPILER.0, TARGET, &stale);
    std::fs::write(path(root, resealed), stale).unwrap();
    assert!(matches!(
        read(resealed),
        Err(AdmissionError::Unsupported("prepared library version"))
    ));

    let mut fixture = Fixture::leaf();
    let entry = fixture.recipe.bodies[0];
    let helper = fixture.body("helper", "()", "", "return");
    let mut library = PreparedLibrary::new(COMPILER.0, image, TARGET, vec![app_supply(false)]);
    for pair in [entry, helper] {
        verify(&mut library, &fixture, &pair, UNBOUND);
    }
    let libraries = [read(library.publish(root).unwrap()).unwrap()];
    assert!(libraries[0].covers_pair(&entry));
    let evidence = PreparedEvidence(&libraries);
    let budget = crate::code_admission::limits::local_budget();
    assert!(
        evidence
            .installed(&entry, &budget.debit())
            .unwrap()
            .is_none()
    );
    let installed = evidence
        .installed(&helper, &budget.debit())
        .unwrap()
        .unwrap();
    assert_eq!(
        installed.abi.identity,
        crate::test_fixtures::admission::identity("helper")
    );
}
