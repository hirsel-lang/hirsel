use crate::source_delta::Uses;
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::source::{
    CodegenRemark, ItemSource, LlvmVectorizationOutcome, NativeDebug, NativeLocation, ReleaseSite,
    RemarkKind, ScopeKind as CoreScopeKind, SourceFile, SourceMap, release_debug_owner,
};
use hirsel_native_link::native_debug::{
    CodeRange, CodeSection, DebugFile, DebugScope, DebugUnit, LineRow, LineSequence, ScopeKind,
    SourcePosition,
};
use rustc_hash::FxHashMap;
use std::sync::Arc;

pub trait SourceBindings {
    fn files(&self) -> &[SourceFile];
    fn points(&self, file: &str) -> Option<&[(u32, u32)]>;
    fn item(&self, item: &DefPath) -> Option<ItemSource>;
}

impl SourceBindings for SourceMap {
    fn files(&self) -> &[SourceFile] {
        &self.files
    }

    fn points(&self, file: &str) -> Option<&[(u32, u32)]> {
        self.points.get(file).map(Vec::as_slice)
    }

    fn item(&self, item: &DefPath) -> Option<ItemSource> {
        self.items.get(item).copied()
    }
}

struct FileIndex {
    lines: Vec<usize>,
    excess: Vec<(usize, usize)>,
}

impl FileIndex {
    fn new(text: &str) -> Self {
        let mut lines = vec![0];
        let mut excess = Vec::new();
        let mut total = 0;
        for (at, c) in text.char_indices() {
            if c == '\n' {
                lines.push(at + 1);
            } else if !c.is_ascii() {
                total += c.len_utf8() - 1;
                excess.push((at + c.len_utf8(), total));
            }
        }
        Self { lines, excess }
    }

    fn excess(&self, byte: usize) -> usize {
        let n = self.excess.partition_point(|&(at, _)| at <= byte);
        n.checked_sub(1).map_or(0, |i| self.excess[i].1)
    }

    fn position(&self, byte: usize) -> (u64, u64) {
        let line = self.lines.partition_point(|&at| at <= byte) - 1;
        let start = self.lines[line];
        (
            line as u64 + 1,
            (byte - start - (self.excess(byte) - self.excess(start))) as u64 + 1,
        )
    }
}

struct File<'a> {
    points: Option<&'a [(u32, u32)]>,
    index: Option<FileIndex>,
}

struct Sources<'a> {
    map: &'a dyn SourceBindings,
    files: FxHashMap<u32, File<'a>>,
    release: FxHashMap<DefPath, Vec<Option<(ItemSource, u32)>>>,
}

impl<'a> Sources<'a> {
    fn new(map: &'a dyn SourceBindings, release: &[ReleaseSite]) -> Self {
        let mut sources = Self {
            map,
            files: FxHashMap::default(),
            release: FxHashMap::default(),
        };
        for binding in release {
            let item = sources.map.item(&binding.item);
            let rows = sources
                .release
                .entry(release_debug_owner(&binding.item, binding.partition))
                .or_default();
            debug_assert_eq!(rows.len(), binding.ordinal as usize);
            rows.push(item.map(|item| (item, binding.start)));
        }
        sources
    }

    fn resolve(&self, owner: &DefPath, start: u32) -> Option<(ItemSource, u32)> {
        if let Some(item) = self.map.item(owner) {
            Some((item, start))
        } else {
            self.release
                .get(owner)?
                .get(start as usize)
                .copied()
                .flatten()
        }
    }

    fn locate(
        &mut self,
        items: &[DefPath],
        owners: &mut [Option<Option<ItemSource>>],
        location: Option<NativeLocation>,
    ) -> Option<SourcePosition> {
        let (item, start) = location.and_then(|location| {
            let index = location.item as usize;
            let map = self.map;
            match *owners[index].get_or_insert_with(|| map.item(&items[index])) {
                Some(item) => Some((item, location.start)),
                None => self
                    .release
                    .get(&items[index])?
                    .get(location.start as usize)
                    .copied()
                    .flatten(),
            }
        })?;
        let (line, column) = self.coordinates(item, start)?;
        Some(SourcePosition {
            file: item.file,
            line,
            column,
        })
    }

    fn coordinates(&mut self, item: ItemSource, start: u32) -> Option<(u64, u64)> {
        let map = self.map;
        let source = &map.files()[item.file as usize];
        let file = self.files.entry(item.file).or_insert_with(|| File {
            points: map.points(&source.path),
            index: None,
        });
        let offset = item.file_offset as usize + start as usize;
        match file.points {
            Some(points) => {
                let &(line, column) = points.get(offset)?;
                Some((u64::from(line), u64::from(column)))
            }
            None => Some(
                file.index
                    .get_or_insert_with(|| FileIndex::new(&source.text))
                    .position(offset),
            ),
        }
    }
}

fn debug_files(sources: &dyn SourceBindings) -> Vec<DebugFile<'_>> {
    sources
        .files()
        .iter()
        .map(|file| DebugFile {
            path: &file.path,
            digest: (file.digest.0 != [0; 32]).then_some(file.digest),
        })
        .collect()
}

fn encode_remarks(
    sources: &mut Sources<'_>,
    remarks: &[CodegenRemark],
) -> Result<Option<Vec<u8>>, String> {
    if remarks.is_empty() {
        return Ok(None);
    }
    let mut counts = std::collections::BTreeMap::new();
    for remark in remarks {
        let Some((item, start)) = sources.resolve(&remark.owner, remark.start) else {
            continue;
        };
        let Some((line, column)) = sources.coordinates(item, start) else {
            continue;
        };
        let file = &sources.map.files()[item.file as usize].path;
        *counts
            .entry((
                &remark.definition,
                &remark.linkage,
                file,
                line,
                column,
                &remark.kind,
            ))
            .or_insert(0u64) += 1;
    }
    let records = counts
        .into_iter()
        .map(|((definition, linkage, file, line, col, kind), count)| {
            let (kind, outcome, llvm) = match kind {
                RemarkKind::BoundsCheck => ("bounds_check", "elided", None),
                RemarkKind::OverflowCheck => ("overflow_check", "elided", None),
                RemarkKind::StepSync => ("step_sync", "coalesced", None),
                RemarkKind::LlvmPipeline(pipeline) => (
                    "llvm_pipeline",
                    "selected",
                    Some(serde_json::json!({ "pipeline": pipeline })),
                ),
                RemarkKind::LlvmVectorization {
                    pipeline,
                    pass,
                    outcome,
                    reason,
                    vector_width,
                    interleave,
                } => {
                    let outcome = match outcome {
                        LlvmVectorizationOutcome::Passed => "passed",
                        LlvmVectorizationOutcome::Missed => "missed",
                        LlvmVectorizationOutcome::Analysis => "analysis",
                    };
                    let mut details = serde_json::json!({
                        "pipeline": pipeline,
                        "pass": pass,
                        "reason": reason,
                    });
                    if let Some(width) = vector_width {
                        details["vector_width"] = (*width).into();
                    }
                    if let Some(count) = interleave {
                        details["interleave"] = (*count).into();
                    }
                    ("llvm_vectorization", outcome, Some(details))
                }
            };
            (
                definition.to_string(),
                linkage,
                file,
                line,
                col,
                kind,
                outcome,
                count,
                llvm,
            )
        })
        .collect::<Vec<_>>();
    serde_json::to_vec(&records)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn project_unit<'a>(
    product: &'a NativeDebug,
    sources: &mut Sources<'_>,
    mut resolve: impl FnMut(
        Option<NativeLocation>,
        &mut dyn FnMut() -> Option<SourcePosition>,
    ) -> Option<SourcePosition>,
) -> DebugUnit<'a> {
    let mut owners = vec![None; product.items.len()];
    let mut cached: FxHashMap<Option<NativeLocation>, Option<SourcePosition>> =
        FxHashMap::default();
    let mut position = |loc: Option<NativeLocation>| {
        if let Some(&pos) = cached.get(&loc) {
            return pos;
        }
        let mut locate = || sources.locate(&product.items, &mut owners, loc);
        let pos = resolve(loc, &mut locate);
        cached.insert(loc, pos);
        pos
    };
    let sections = product
        .sections
        .iter()
        .map(|section| CodeSection {
            symbol: &section.symbol,
            size: section.size,
        })
        .collect();
    let sequences = product
        .sequences
        .iter()
        .map(|sequence| LineSequence {
            range: CodeRange {
                section: sequence.range.section,
                begin: sequence.range.begin,
                end: sequence.range.end,
            },
            rows: sequence
                .rows
                .iter()
                .map(|row| LineRow {
                    offset: row.offset,
                    position: position(row.source),
                })
                .collect(),
        })
        .collect();
    let scopes = product
        .scopes
        .iter()
        .map(|scope| DebugScope {
            parent: scope.parent,
            origin: scope.origin,
            kind: match &scope.kind {
                CoreScopeKind::Function { linkage } => ScopeKind::Function { linkage },
                CoreScopeKind::Inline => ScopeKind::Inline,
            },
            name: &scope.name,
            declaration: position(scope.declaration),
            call: position(scope.call),
            ranges: scope
                .ranges
                .iter()
                .map(|range| CodeRange {
                    section: range.section,
                    begin: range.begin,
                    end: range.end,
                })
                .collect(),
        })
        .collect();
    DebugUnit {
        sections,
        sequences,
        scopes,
    }
}

pub fn bind_object<'a>(
    products: impl IntoIterator<Item = &'a NativeDebug>,
    sources: &dyn SourceBindings,
    release: &[ReleaseSite],
    remarks: &[CodegenRemark],
    target: &str,
) -> Result<Vec<u8>, String> {
    let files = debug_files(sources);
    let mut resolved = Sources::new(sources, release);
    let remarks_section = encode_remarks(&mut resolved, remarks)?;
    let units = products
        .into_iter()
        .map(|product| project_unit(product, &mut resolved, |_, locate| locate()));
    hirsel_native_link::native_debug::bind(units, &files, remarks_section.as_deref(), target)
}

pub(crate) fn bind_detached<'a>(
    products: impl IntoIterator<Item = &'a Arc<NativeDebug>>,
    sources: &dyn SourceBindings,
    map: Option<ContentHash>,
    release: &[ReleaseSite],
    remarks: &[CodegenRemark],
    image: &[u8],
) -> Result<Vec<u8>, String> {
    let files = debug_files(sources);
    // Release locations depend on entry-plan sites outside the map's key.
    let map = map.filter(|_| release.is_empty());
    let mut resolved = Sources::new(sources, release);
    let remarks_section = encode_remarks(&mut resolved, remarks)?;
    let units = products.into_iter().map(|rows| {
        let mut lookups = Positions::new(rows, map);
        let unit = project_unit(rows.as_ref(), &mut resolved, |loc, locate| {
            lookups.resolve(loc, locate)
        });
        lookups.finish();
        unit
    });
    hirsel_native_link::native_debug::bind_linked(units, &files, remarks_section.as_deref(), image)
}

type Rows = FxHashMap<Option<NativeLocation>, Option<SourcePosition>>;
pub(crate) type Locations = Arc<(Rows, Uses)>;

struct Positions<'a> {
    product: &'a Arc<NativeDebug>,
    key: Option<(ContentHash, usize)>,
    prior: Option<Locations>,
    located: Rows,
    uses: Uses,
}

impl<'a> Positions<'a> {
    fn new(product: &'a Arc<NativeDebug>, map: Option<ContentHash>) -> Self {
        let key = map.map(|map| (map, Arc::as_ptr(product) as usize));
        let prior = key.and_then(|key| {
            DEBUG_POSITIONS
                .get(&key)
                .or_else(|| {
                    let transition = crate::source_delta::transition(key.0)?;
                    let prior = DEBUG_POSITIONS.get(&(transition.from, key.1))?;
                    transition.keeps(&prior.1.1).then_some(prior)
                })
                .map(|(_, positions)| positions)
        });
        Self {
            product,
            key,
            prior,
            located: Rows::default(),
            uses: Uses::default(),
        }
    }

    fn resolve(
        &mut self,
        loc: Option<NativeLocation>,
        locate: &mut dyn FnMut() -> Option<SourcePosition>,
    ) -> Option<SourcePosition> {
        if let Some(&at) = self.prior.as_ref().and_then(|prior| prior.0.get(&loc)) {
            return at;
        }
        let at = locate();
        if self.key.is_some() {
            if let Some(location) = loc {
                self.uses
                    .looked_up(&self.product.items[location.item as usize]);
            }
            if let Some(pos) = at {
                self.uses.landed(pos.file);
            }
            self.located.insert(loc, at);
        }
        at
    }

    fn finish(mut self) {
        let Some(key) = self.key else { return };
        let locations = if self.located.is_empty() {
            let Some(prior) = self.prior else { return };
            prior
        } else {
            if let Some(prior) = self.prior {
                self.located
                    .extend(prior.0.iter().map(|(&loc, &at)| (loc, at)));
                self.uses.extend(&prior.1);
            }
            Arc::new((self.located, self.uses))
        };
        // Holding the rows prevents another product from acquiring their address.
        DEBUG_POSITIONS.insert(key, (Arc::clone(self.product), locations));
    }
}

/// Where each location of a shared product's debug rows lands in a source
/// map, by the map's key and the rows' address; the entry holds the rows,
/// so that address names them while it is remembered.
pub(crate) static DEBUG_POSITIONS: crate::working_sets::Memo<
    (ContentHash, usize),
    (
        Arc<hirsel_core_ir::source::NativeDebug>,
        crate::native_debug::positions::Locations,
    ),
> = crate::working_sets::Memo::new().shed(crate::working_sets::Shed::HEAVY_BUILD);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn indexed_scalar_positions_match_the_source_map() {
        let item = DefPath::from_full("app@1/main/f").unwrap();
        let items = [item.clone()];
        let text = "// π\n\tλ雪\r\nabc\t🙂\n";
        let map = SourceMap {
            points: Default::default(),
            files: vec![SourceFile {
                path: "unicode.hirsel".into(),
                digest: ContentHash([0; 32]),
                text: text.into(),
            }],
            items: BTreeMap::from([(
                item.clone(),
                ItemSource {
                    file: 0,
                    file_offset: 0,
                },
            )]),
        };
        let mut sources = Sources::new(&map, &[]);
        let positions = map.positions();
        for byte in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
            let location = Some(NativeLocation {
                item: 0,
                start: byte as u32,
            });
            let pos = sources.locate(&items, &mut [None], location).unwrap();
            let (_, line, column) = positions.position(&item, byte as u32).unwrap();
            assert_eq!((pos.line, pos.column), (u64::from(line), u64::from(column)));
        }
        assert_eq!(sources.files.len(), 1);
    }
}
