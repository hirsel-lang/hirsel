use super::*;
use hirsel_pkg::publication_closure::Key;

pub fn bundle_key(kind: ObjectKind, hash: ContentHash) -> Key {
    Key {
        kind: kind.code(),
        digest: hash.0,
    }
}

pub fn decode_bundle_recipe(
    root: ContentHash,
    recipe_bytes: &[u8],
    limits: &AdmissionLimits,
    held: &Debit<'_>,
) -> Result<Recipe, AdmissionError> {
    if recipe_bytes.len() > limits.recipe_bytes {
        return Err(AdmissionError::limit_with(
            Limit::RecipeBytes,
            LimitContext {
                recipe: Some(root),
                object_kind: Some(ObjectKind::Recipe),
                hash: Some(root),
                used: Some(recipe_bytes.len() as u64),
                limit: Some(limits.recipe_bytes as u64),
            },
        ));
    }
    check_recipe_hash(recipe_bytes, root)?;
    Recipe::decode(recipe_bytes, held).map_err(|e| {
        AdmissionError::from(e).with_limit_context(Some(root), Some(ObjectKind::Recipe), Some(root))
    })
}
