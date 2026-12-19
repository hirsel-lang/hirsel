use super::{Content, Core, PathTree, Reader, add_files, admit_path, ordered};
use bytes::Bytes;
use std::collections::BTreeMap;

const LIMIT: usize = 64;
pub const ASSET_BYTES: usize = 1 << 20;
pub const ASSET_OVERFLOW: &str = "over the limit of 1048576 asset bytes";

pub(crate) fn asset_count(count: usize) -> Result<(), String> {
    if count > LIMIT {
        return Err(format!("over the limit of {LIMIT} assets"));
    }
    Ok(())
}

pub(crate) fn asset_path(path: &str, minimum: Core) -> Result<&'static str, String> {
    let suffix = [
        ".js", ".mjs", ".wasm", ".css", ".json", ".wgsl", ".woff2", ".png", ".webp", ".bin",
    ]
    .into_iter()
    .find(|suffix| path.ends_with(suffix))
    .ok_or_else(|| format!("bad path {path:?}: does not end in an admitted asset suffix"))?;
    let since = Core::new(0, 6, 0);
    if minimum != Core::LOCAL && minimum < since {
        return Err(format!(
            "min_hirsel: {suffix} assets require Hirsel {since} or later"
        ));
    }
    Ok(suffix)
}

impl Content {
    pub(super) fn check_assets(&self, files: usize) -> Result<(), String> {
        if self.assets.is_empty() {
            return Ok(());
        }
        asset_count(self.assets.len())?;
        add_files(files, self.assets.len())?;
        let mut paths = PathTree::default();
        for path in self.files.keys() {
            paths.insert(path)?;
        }
        for module in self.foreign.values() {
            match &module.code {
                super::ForeignCode::Native { archives, .. } => {
                    for row in archives.values() {
                        paths.insert(&row.path)?;
                    }
                }
                super::ForeignCode::Wasm { module: row, .. } => paths.insert(&row.path)?,
            }
        }
        let mut remaining = ASSET_BYTES;
        for (path, body) in &self.assets {
            admit_path(&mut paths, path, asset_path(path, self.min_hirsel)?)?;
            remaining = remaining.checked_sub(body.len()).ok_or(ASSET_OVERFLOW)?;
        }
        Ok(())
    }
}

pub(super) fn decode(
    input: &mut Reader<'_>,
    bytes: &Bytes,
    paths: &mut PathTree,
    files: usize,
    minimum: Core,
) -> Result<BTreeMap<String, Bytes>, String> {
    let count = input.count()?;
    asset_count(count)?;
    add_files(files, count)?;
    let mut remaining = ASSET_BYTES;
    let mut assets = BTreeMap::new();
    for _ in 0..count {
        let path = input.text()?;
        admit_path(paths, path, asset_path(path, minimum)?)?;
        ordered(
            assets
                .last_key_value()
                .map(|(key, _): (&String, _)| key.as_str()),
            path,
            "assets",
            &path,
        )?;
        let len = input.count()?;
        remaining = remaining.checked_sub(len).ok_or(ASSET_OVERFLOW)?;
        assets.insert(path.to_owned(), bytes.slice_ref(input.raw(len)?));
    }
    Ok(assets)
}
