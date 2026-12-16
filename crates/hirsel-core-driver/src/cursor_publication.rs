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

#[cfg(test)]
#[test]
fn reopened_cursor_publication_requires_its_checked_source_cache() {
    use crate::code_admission::limits::local_admission_limits;
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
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
    let options = crate::test_fixtures::native_options(compiler, Backend::Cranelift, dir.path());
    let reached = product.reachable_recipe(&entry, &options).unwrap();
    let store = CodeStore::new(dir.path().join("published"));
    let (root, _) = product
        .publish_recipe(&entry, &reached, &options, &store, 0)
        .unwrap();
    drop(reached);
    drop(product);
    drop(store);
    let store = CodeStore::new(dir.path().join("published"));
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
