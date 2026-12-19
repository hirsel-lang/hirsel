//! Stored code objects read back with their length, digest and decode budget checked.
use crate::code_store::{CodeStore, Object, ObjectKind};
use crate::{AdmissionError, Limit, LimitContext, check_hash, check_recipe_hash};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::decode::Debit;
use hirsel_core_ir::release_recipe::ObjectRef;
use std::io::{self, Read};

pub fn read_recipe(
    store: &CodeStore,
    root: ContentHash,
    max_bytes: usize,
    budget: &Debit<'_>,
) -> Result<Vec<u8>, AdmissionError> {
    let file = open_object(store, ObjectKind::Recipe, root)?;
    let len = file.len();
    if len > max_bytes as u64 {
        return Err(AdmissionError::limit_with(
            Limit::RecipeBytes,
            LimitContext {
                recipe: Some(root),
                object_kind: Some(ObjectKind::Recipe),
                hash: Some(root),
                used: Some(len),
                limit: Some(max_bytes as u64),
            },
        ));
    }
    read_verified(
        file,
        ObjectKind::Recipe,
        &ObjectRef { hash: root, len },
        budget,
    )
    .map_err(|e| e.with_limit_context(Some(root), Some(ObjectKind::Recipe), Some(root)))
}

pub fn open_object(
    store: &CodeStore,
    kind: ObjectKind,
    hash: ContentHash,
) -> Result<Object, AdmissionError> {
    store
        .open(kind, hash)
        .map_err(|error| object_error(hash, error))
}

pub fn object_error(hash: ContentHash, error: io::Error) -> AdmissionError {
    match error.kind() {
        io::ErrorKind::NotFound => AdmissionError::Missing(hash),
        _ => AdmissionError::Io(error),
    }
}

pub fn read_stored_object(
    store: &CodeStore,
    kind: ObjectKind,
    object: &ObjectRef,
    budget: &Debit<'_>,
) -> Result<Vec<u8>, AdmissionError> {
    read_verified(open_object(store, kind, object.hash)?, kind, object, budget)
}

/// `verify_release` checks every loaded object's
/// length and digest, so its loaders read with this and skip a second hash.
pub fn read_stored_unverified(
    store: &CodeStore,
    kind: ObjectKind,
    object: &ObjectRef,
    budget: &Debit<'_>,
) -> Result<Vec<u8>, AdmissionError> {
    read_unverified(open_object(store, kind, object.hash)?, kind, object, budget)
}

pub fn read_verified(
    file: Object,
    kind: ObjectKind,
    object: &ObjectRef,
    budget: &Debit<'_>,
) -> Result<Vec<u8>, AdmissionError> {
    let bytes = read_unverified(file, kind, object, budget)?;
    if kind == ObjectKind::Recipe {
        check_recipe_hash(&bytes, object.hash)?;
    } else {
        check_hash(kind.hash(&bytes), object.hash)?;
    }
    Ok(bytes)
}

pub fn read_unverified(
    mut file: Object,
    kind: ObjectKind,
    object: &ObjectRef,
    budget: &Debit<'_>,
) -> Result<Vec<u8>, AdmissionError> {
    if file.len() != object.len {
        return Err(AdmissionError::Hash(object.hash));
    }
    let length = usize::try_from(object.len).map_err(|_| {
        AdmissionError::limit_with(
            Limit::ObjectBytes,
            LimitContext {
                object_kind: Some(kind),
                hash: Some(object.hash),
                used: Some(object.len),
                ..LimitContext::default()
            },
        )
    })?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).map_err(|_| {
        AdmissionError::limit_with(
            Limit::ObjectBytes,
            LimitContext {
                object_kind: Some(kind),
                hash: Some(object.hash),
                used: Some(object.len),
                ..LimitContext::default()
            },
        )
    })?;
    let mut scratch = [0; 8192];
    while bytes.len() < length {
        budget.check().map_err(|e| {
            AdmissionError::from(e).with_limit_context(None, Some(kind), Some(object.hash))
        })?;
        let size = (length - bytes.len()).min(scratch.len());
        let n = file
            .read(&mut scratch[..size])
            .map_err(AdmissionError::Io)?;
        if n == 0 {
            return Err(AdmissionError::Hash(object.hash));
        }
        bytes.extend_from_slice(&scratch[..n]);
    }
    if file.read(&mut [0; 1]).map_err(AdmissionError::Io)? != 0 {
        return Err(AdmissionError::Hash(object.hash));
    }
    budget.check().map_err(|e| {
        AdmissionError::from(e).with_limit_context(None, Some(kind), Some(object.hash))
    })?;
    Ok(bytes)
}
