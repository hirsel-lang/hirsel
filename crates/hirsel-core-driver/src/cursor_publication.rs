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
