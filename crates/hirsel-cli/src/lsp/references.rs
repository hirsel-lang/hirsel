use super::diagnostics::uri;
use super::documents::{Encoding, Position};
use super::navigation::range;
use super::snapshot::EditorSnapshot;
use serde_json::{Value, json};
use std::path::Path;

impl EditorSnapshot {
    pub(super) fn references(
        &self,
        path: &Path,
        position: Position,
        include_declaration: bool,
        encoding: Encoding,
    ) -> Option<Value> {
        let offset = self.offset(path, position, encoding)?;
        let (key, _) = self.references.at(path, offset)?;
        let locations = self
            .references
            .occurrences(key)
            .filter(|site| include_declaration || !site.declaration)
            .map(|site| {
                Some(json!({
                    "uri": uri(&site.path, &self.inputs.overlay),
                    "range": range(self.origins.get(&site.path)?, site.span(), encoding)?,
                }))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(json!(locations))
    }

    pub(super) fn document_highlights(
        &self,
        path: &Path,
        position: Position,
        encoding: Encoding,
    ) -> Option<Value> {
        let offset = self.offset(path, position, encoding)?;
        let (key, _) = self.references.at(path, offset)?;
        let highlights = self
            .references
            .occurrences(key)
            .filter(|site| site.path.as_path() == path)
            .filter_map(|site| {
                Some(json!({
                    "range": range(self.origins.get(&site.path)?, site.span(), encoding)?,
                    "kind": if site.declaration { 3 } else { 2 },
                }))
            })
            .collect::<Vec<_>>();
        Some(json!(highlights))
    }
}
