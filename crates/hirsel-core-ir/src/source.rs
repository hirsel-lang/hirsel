use hirsel_core_ids::DefPath;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceMap {
    pub files: Vec<SourceFile>,
    pub items: BTreeMap<DefPath, ItemSource>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceFile {
    pub path: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ItemSource {
    pub file: u32,
    pub file_offset: u32,
}

impl SourceMap {
    pub fn positions(&self) -> SourcePositions<'_> {
        let files = self
            .files
            .iter()
            .map(|file| {
                let mut starts = vec![0];
                starts.extend(file.text.match_indices('\n').map(|(byte, _)| byte + 1));
                (Arc::from(file.path.as_str()), starts)
            })
            .collect();
        SourcePositions { map: self, files }
    }
}

pub struct SourcePositions<'a> {
    map: &'a SourceMap,
    files: Vec<(Arc<str>, Vec<usize>)>,
}

impl SourcePositions<'_> {
    pub(crate) fn annex_position(
        &self,
        item: &DefPath,
        start: u32,
    ) -> Option<(Arc<str>, u32, u32)> {
        if !has_local_site(item) {
            return None;
        }
        let binding = self.map.items.get(item)?;
        let index = binding.file as usize;
        let offset = (binding.file_offset + start) as usize;
        let (path, starts) = &self.files[index];
        let line = starts.partition_point(|&start| start <= offset);
        let text = &self.map.files[index].text;
        let column = text.get(starts[line - 1]..offset)?.chars().count() as u32 + 1;
        Some((Arc::clone(path), line as u32, column))
    }
}

// Core definitions read their caller's site even in an installed image
// whose source map contains the entire library.
fn has_local_site(item: &DefPath) -> bool {
    !item.package_is("core", "1")
}

#[cfg(test)]
pub fn module_sources(module: &crate::Module) -> SourceMap {
    let mut ends = vec![0u32; module.items.len()];
    for body in module.functions.iter().filter_map(|f| f.body.as_ref()) {
        let blocks = body.blocks.iter().map(|b| &b.anchor);
        for anchor in body.inst_anchors.iter().chain(blocks).flatten() {
            let end = &mut ends[anchor.item.index()];
            *end = (*end).max(anchor.end.max(anchor.start) + 1);
        }
    }
    SourceMap {
        files: module
            .items
            .iter()
            .zip(&ends)
            .map(|(item, &end)| SourceFile {
                path: item.to_string(),
                text: " ".repeat(end as usize),
            })
            .collect(),
        items: module
            .items
            .iter()
            .enumerate()
            .map(|(file, item)| {
                let file = u32::try_from(file).expect("item count fits a file index");
                (
                    item.clone(),
                    ItemSource {
                        file,
                        file_offset: 0,
                    },
                )
            })
            .collect(),
    }
}

pub(crate) fn inherits_site(instance: &crate::InstanceKey) -> bool {
    !has_local_site(&instance.definition) || instance.definition.0.name.contains('$')
}
