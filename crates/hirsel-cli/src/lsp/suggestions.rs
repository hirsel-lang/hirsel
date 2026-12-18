use super::navigation::range;
use super::rename::Graph;
use super::snapshot::EditorSnapshot;
use super::text::{Encoding, Position};
use hirsel_compiler_worker::completion;
use serde_json::{Value, json};
use std::path::Path;

impl Graph {
    pub(super) fn completion(&self) -> completion::Graph<'_> {
        completion::Graph {
            index: &self.index,
            files: &self.files,
            resolutions: &self.resolutions,
            callables: &self.callables,
            field_types: &self.field_types,
        }
    }
}

impl EditorSnapshot {
    pub(super) fn complete(
        &self,
        path: &Path,
        position: Position,
        encoding: Encoding,
    ) -> Option<Value> {
        let text = self.origins.get(path)?;
        let offset = self.offset(path, position, encoding)?;
        let &(graph_id, file_id) = self.graph_sources.get(path)?;
        let found = completion::complete(
            &self.graphs[graph_id].completion(),
            file_id,
            &text.bytes,
            offset,
            self.completion_types.get(path),
            &super::text::format,
        )?;
        let edit_range = range(text, found.span, encoding)?;
        let items = found
            .items
            .into_iter()
            .map(|row| {
                let mut item = json!({"label": row.label, "kind": row.kind, "sortText": row.sort,
                    "textEdit": {"range": edit_range, "newText": row.label}});
                if let Some(detail) = row.detail {
                    item["detail"] = json!(detail);
                }
                if let Some(doc) = row.documentation {
                    item["documentation"] = json!({"kind": "markdown", "value": doc});
                }
                item
            })
            .collect();
        Some(Value::Array(items))
    }
}
