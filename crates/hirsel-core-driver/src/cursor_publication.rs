//! A checked source product can authorize the same admitted closure after
//! reopening. Neither recipe bytes nor an exchanged object carries authority.
use super::*;
use hirsel_core_ids::CompilerIdentity;

// Only use the user's authenticated local cache. Never consult a product,
// remote builder, package layer, or the publication's own CodeStore here.
fn receipts(store: &Store, compiler: CompilerIdentity) -> Store {
    store.side(ContentHash::of_parts(
        "hirsel.checked-cursor-publication.v1",
        [&compiler.0.0[..], &compiler.checker().0.0[..]],
    ))
}

pub(super) fn remember(
    compiler: CompilerIdentity,
    cas: &Path,
    root: ContentHash,
) -> io::Result<()> {
    let store = receipts(&Store::cas(cas)?, compiler);
    store.put_keyed(root, &root.0)?;
    store.commit()
}

pub(super) fn checked(
    store: &Store,
    compiler: CompilerIdentity,
    root: ContentHash,
) -> io::Result<bool> {
    Ok(receipts(store, compiler).get_bounded(root, 32)?.as_deref() == Some(&root.0[..]))
}

impl NativeOptions {
    /// Isolate packed compilation writes without moving the checked publication
    /// lookup into the writer's disposable object cache.
    pub fn use_place_scratch(&mut self, scratch: PathBuf) {
        let original = std::mem::replace(&mut self.cas, scratch);
        self.place_publications.get_or_insert(original);
    }

    pub(super) fn place_store(&self, root: ContentHash) -> io::Result<(Store, bool)> {
        let store = Store::cas(&self.cas)?;
        let Some(path) = &self.place_publications else {
            let authorized = checked(&store, self.compiler, root)?;
            return Ok((store, authorized));
        };
        // Suppress pack forwarding on this read from the publisher's cache.
        let publications = Store::flat_reader(path).overlay();
        if !checked(&publications, self.compiler, root)? {
            return Ok((store, false));
        }
        // A session reuses members across recipes. A later request without a
        // receipt must not hit a cursor object emitted by a checked request.
        let checked = store.side(ContentHash::of_bytes(b"hirsel.checked-place-scratch.v1"));
        Ok((checked, true))
    }
}

#[cfg(test)]
pub(in crate::native) fn clone_recipe(
    dir: &tempfile::TempDir,
    backend: Backend,
) -> (NativeOptions, CodeStore, ContentHash) {
    use std::fs;
    let app = dir.path().join("app");
    fs::create_dir(&app).unwrap();
    fs::write(
        app.join("main.hirsel"),
        r#"
type Rows { xs: List[u64] }
fn main() -> Result[(), ()] {
    let mut xs: List[u64] = list.with_capacity(1025)
    list.fill(mut xs, 1025, 37u64)
    let rows = Rows(xs: take xs)
    let other: Rows = clone(rows)
    assert(other.xs[1024] == 37)
    Ok(())
}
"#,
    )
    .unwrap();
    let libraries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let request =
        crate::CheckRequest::program(&app, &libraries, &dir.path().join("store")).unwrap();
    let entry = request.entry.clone().unwrap();
    let compiler = hirsel_compiler_id::IDENTITY;
    let product = crate::Driver::new(compiler)
        .check(request, &mut crate::Meter::new(false))
        .unwrap();
    let mut options = crate::test_fixtures::native_options(compiler, backend, dir.path());
    if backend == Backend::Llvm {
        options.codegen = hirsel_core_ids::CodegenProfile::Speed;
    }
    let reached = product.reachable_recipe(&entry, &options).unwrap();
    let store = CodeStore::new(dir.path().join("published"));
    let (root, _) = product
        .publish_recipe(&entry, &reached, &options, &store, 0)
        .unwrap();
    drop(reached);
    drop(product);
    drop(store);
    let store = CodeStore::new(dir.path().join("published"));
    (options, store, root)
}

#[cfg(test)]
#[test]
fn reopened_cursor_publication_requires_its_checked_source_cache() {
    use crate::code_admission::limits::local_admission_limits;
    let dir = tempfile::tempdir().unwrap();
    let (options, store, root) = clone_recipe(&dir, Backend::Cranelift);
    let compiler = options.compiler;
    let reopen = || Publication::open(compiler, &store, root, &local_admission_limits()).unwrap();
    let local = Store::cas(&options.cas).unwrap();
    assert!(checked(&local, compiler, root).unwrap());
    assert!(!checked(&local, CompilerIdentity::new(ContentHash([3; 32])), root).unwrap());
    assert!(!checked(&local, compiler, ContentHash([4; 32])).unwrap());
    let mut other = options.clone();
    other.cas = dir.path().join("unrelated");
    let refusal = reopen()
        .assemble(&other, Default::default())
        .err()
        .expect("authority required");
    assert!(
        refusal.to_string().contains("untrusted core work cursor"),
        "{refusal:?}"
    );
    assert!(!dir.path().join("program").exists());
    let build = reopen().assemble(&options, Default::default()).unwrap();
    assert!(
        std::process::Command::new(build.executable)
            .status()
            .unwrap()
            .success()
    );
}

#[cfg(test)]
#[test]
fn packed_cursor_emission_requires_the_publishers_receipt_even_with_scratch() {
    use crate::code_admission::limits::local_admission_limits;
    use place_members::Members;
    let dir = tempfile::tempdir().unwrap();
    let (mut options, code, root) = clone_recipe(&dir, Backend::Cranelift);
    options.output_kind = OutputKind::Module;
    let emit = |mut options: NativeOptions| {
        let mut release = admit_local(
            options.compiler,
            &code,
            root,
            &local_admission_limits(),
            &NativeSemantics,
        )
        .unwrap();
        let source = release.source();
        let mut units = release.serving(true, None, |m| m).units;
        units.retain(|id, unit| {
            id.definition.to_string() == "core@1/core/$clone"
                && hirsel_core_ir::paired_work::uses_cursors(&unit.module.transient())
        });
        assert!(!units.is_empty());
        let count = units.len();
        options.use_place_scratch(dir.path().join("writer"));
        let (scratch, authorized) = options.place_store(release.root()).unwrap();
        let mut members = Members::default();
        let previous = Members::previous(None, &units);
        let facts = Members::facts_all(&previous, &units, &release.recipe().toolchain).unwrap();
        let contracts = members.contracts(None, &units, &facts).unwrap();
        let placed = members.units(
            None,
            hirsel_mod::abi(),
            (&scratch, Some(&source), authorized),
            (units, &facts, previous),
            &options,
            &contracts,
        )?;
        assert_eq!(placed.len(), count);
        Ok::<_, NativeStop>(())
    };
    let mut unrelated = options.clone();
    unrelated.cas = dir.path().join("unrelated");
    let refuse = || {
        let error = emit(unrelated.clone()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "emit core@1/core/$clone: untrusted core work cursor"
        );
    };
    refuse();
    emit(options.clone()).unwrap();
    let scratch = Store::cas(&dir.path().join("writer")).unwrap();
    assert!(!checked(&scratch, options.compiler, root).unwrap());
    refuse();
}
