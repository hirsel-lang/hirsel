mod lines;
use super::elf::{self, error};
use gimli::write::{self, Address, AttributeValue, FileId, LineProgram, LineString, UnitEntryId};
use hirsel_core_ids::ContentHash;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DebugFile<'a> {
    pub path: &'a str,
    pub digest: Option<ContentHash>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SourcePosition {
    pub file: u32,
    pub line: u64,
    pub column: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CodeSection<'a> {
    pub symbol: &'a str,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CodeRange {
    pub section: u32,
    pub begin: u64,
    pub end: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LineRow {
    pub offset: u64,
    pub position: Option<SourcePosition>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineSequence {
    pub range: CodeRange,
    pub rows: Vec<LineRow>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeKind<'a> {
    Function { linkage: &'a str },
    Inline,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DebugScope<'a> {
    pub parent: Option<u32>,
    pub origin: Option<u32>,
    pub kind: ScopeKind<'a>,
    pub name: &'a str,
    pub declaration: Option<SourcePosition>,
    pub call: Option<SourcePosition>,
    pub ranges: Vec<CodeRange>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DebugUnit<'a> {
    pub sections: Vec<CodeSection<'a>>,
    pub sequences: Vec<LineSequence>,
    pub scopes: Vec<DebugScope<'a>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct Position {
    file: FileId,
    line: u64,
    column: u64,
}

struct FileTable<'a> {
    files: &'a [DebugFile<'a>],
    ids: FxHashMap<u32, FileId>,
}

impl<'a> FileTable<'a> {
    fn new(files: &'a [DebugFile<'a>]) -> Self {
        Self {
            files,
            ids: FxHashMap::default(),
        }
    }

    fn position(
        &mut self,
        at: Option<SourcePosition>,
        lines: &mut LineProgram,
    ) -> Result<Option<Position>, String> {
        let Some(at) = at else {
            return Ok(None);
        };
        let Some(file) = self.files.get(at.file as usize) else {
            return Err(format!("debug file index {} out of range", at.file));
        };
        let id = *self.ids.entry(at.file).or_insert_with(|| {
            lines.add_file(
                LineString::String(file.path.as_bytes().to_vec()),
                lines.default_directory(),
                None,
            )
        });
        Ok(Some(Position {
            file: id,
            line: at.line,
            column: at.column,
        }))
    }
}

fn write_remarks_section(object: &mut object::write::Object<'_>, remarks_section: Option<&[u8]>) {
    let Some(data) = remarks_section.filter(|data| !data.is_empty()) else {
        return;
    };
    let section = object.add_section(
        vec![],
        hirsel_observation_format::CODEGEN_REMARK_SECTION
            .as_bytes()
            .to_vec(),
        object::SectionKind::Debug,
    );
    object.append_section_data(section, data, 1);
}

fn location(unit: &mut write::Unit, id: UnitEntryId, p: Option<Position>, call: bool) {
    if let Some(p) = p {
        let (file, line, column) = if call {
            (
                gimli::DW_AT_call_file,
                gimli::DW_AT_call_line,
                gimli::DW_AT_call_column,
            )
        } else {
            (
                gimli::DW_AT_decl_file,
                gimli::DW_AT_decl_line,
                gimli::DW_AT_decl_column,
            )
        };
        let entry = unit.get_mut(id);
        entry.set(file, AttributeValue::FileIndex(Some(p.file)));
        entry.set(line, AttributeValue::Udata(p.line));
        entry.set(column, AttributeValue::Udata(p.column));
    }
}

fn range(
    unit: &mut write::Unit,
    id: UnitEntryId,
    ranges: &[CodeRange],
    address: impl Fn(CodeRange) -> Result<Option<Address>, String>,
) -> Result<(), String> {
    let mut resolved = Vec::with_capacity(ranges.len());
    for &r in ranges {
        if r.begin > r.end {
            return Err("debug scope range is inverted".into());
        }
        if let Some(begin) = address(r)? {
            resolved.push(write::Range::StartLength {
                begin,
                length: r.end - r.begin,
            });
        }
    }
    if resolved.is_empty() {
        return Ok(());
    }
    let ranges = unit.ranges.add(write::RangeList(resolved));
    unit.get_mut(id)
        .set(gimli::DW_AT_ranges, AttributeValue::RangeListRef(ranges));
    Ok(())
}

pub fn bind<'a>(
    units: impl IntoIterator<Item = DebugUnit<'a>>,
    files: &[DebugFile<'_>],
    remarks_section: Option<&[u8]>,
    target: &str,
) -> Result<Vec<u8>, String> {
    let architecture = match hirsel_core_layout::Target::from_triple(target) {
        Some(hirsel_core_layout::Target::X86_64Linux) => object::Architecture::X86_64,
        Some(hirsel_core_layout::Target::Aarch64Linux) => object::Architecture::Aarch64,
        // ld64 copies no DWARF into an image, so a Mach-O image's rows bind
        // once it is linked ([`bind_linked`]), into its detached debug file.
        Some(hirsel_core_layout::Target::Aarch64Darwin) => {
            return Err(format!(
                "a {target} image cannot embed DWARF; its detached debug file (a .dSYM for a release link) holds the rows"
            ));
        }
        Some(
            hirsel_core_layout::Target::Aarch64Ios | hirsel_core_layout::Target::Aarch64IosSim,
        ) => {
            return Err(format!("debug image rows are not built for {target}"));
        }
        None => return Err(format!("no native debug target {target}")),
    };
    let mut object = debug_object(architecture);
    let mut symbols = Vec::new();
    let (mut dwarf, rows) = unit(units, files, |section| {
        let index = symbols.len();
        symbols.push(object.add_symbol(object::write::Symbol {
            name: section.symbol.as_bytes().to_vec(),
            value: 0,
            size: 0,
            kind: object::SymbolKind::Unknown,
            scope: object::SymbolScope::Linkage,
            weak: false,
            section: object::write::SymbolSection::Undefined,
            flags: object::SymbolFlags::None,
        }));
        Some(Address::Symbol {
            symbol: index,
            addend: 0,
        })
    })?;
    let mut sections = write::Sections::new(elf::Section::default());
    write_source_digests(&mut object, files)?;
    write_remarks_section(&mut object, remarks_section);
    dwarf.write(&mut sections).map_err(error)?;
    rows.append(&mut sections.debug_line).map_err(error)?;
    elf::write_sections(&mut object, &sections, &symbols)?;
    object.write().map_err(error)
}

fn debug_object(architecture: object::Architecture) -> object::write::Object<'static> {
    object::write::Object::new(
        object::BinaryFormat::Elf,
        architecture,
        object::Endianness::Little,
    )
}

fn write_source_digests(
    object: &mut object::write::Object<'_>,
    files: &[DebugFile<'_>],
) -> Result<(), String> {
    let digests: std::collections::BTreeMap<_, _> = files
        .iter()
        .filter_map(|file| {
            let digest = file.digest.filter(|digest| digest.0 != [0; 32])?;
            Some((file.path, digest))
        })
        .collect();
    if !digests.is_empty() {
        let section = object.add_section(
            vec![],
            hirsel_observation_format::SOURCE_DIGEST_SECTION
                .as_bytes()
                .to_vec(),
            object::SectionKind::Debug,
        );
        object.append_section_data(section, &serde_json::to_vec(&digests).map_err(error)?, 1);
    }
    Ok(())
}

pub fn bind_linked<'a>(
    units: impl IntoIterator<Item = DebugUnit<'a>>,
    files: &[DebugFile<'_>],
    remarks_section: Option<&[u8]>,
    image: &[u8],
) -> Result<Vec<u8>, String> {
    use object::{Object as _, ObjectSection as _, ObjectSymbol as _};
    let file = object::File::parse(image).map_err(error)?;
    let symbols = match super::detached::format(file.format()).map_err(error)? {
        hirsel_core_layout::ObjectFormat::Elf => file
            .symbols()
            .filter_map(|symbol| {
                let name = symbol.name().ok()?;
                (name.starts_with("__hirsel_debug_") && symbol.section_index().is_some())
                    .then_some((name, symbol.address()))
            })
            .collect::<FxHashMap<_, _>>(),
        // ld64 places Mach-O code function by function, so a Mach-O code
        // piece is a function, named by its symbol without the leading `_`.
        // A name two local symbols share binds no rows.
        hirsel_core_layout::ObjectFormat::MachO => {
            let mut named = FxHashMap::default();
            for symbol in file.symbols() {
                let Some(name) = symbol.name().ok().and_then(|name| name.strip_prefix('_')) else {
                    continue;
                };
                if symbol.section_index().is_some() {
                    named
                        .entry(name)
                        .and_modify(|address| *address = None)
                        .or_insert(Some(symbol.address()));
                }
            }
            named
                .into_iter()
                .filter_map(|(name, address)| Some((name, address?)))
                .collect()
        }
    };
    let (mut dwarf, rows) = unit(units, files, |section| {
        symbols.get(section.symbol).copied().map(Address::Constant)
    })?;
    let mut object = debug_object(file.architecture());
    if file.format() == object::BinaryFormat::Elf {
        // Keep linked Rust/C DWARF in a separate section namespace. Offsets
        // inside those sections belong to the linker's original DWARF.
        for section in file.sections() {
            let Ok(name) = section.name() else { continue };
            if !name.starts_with(".debug_") || section.size() == 0 {
                continue;
            }
            let index = object.add_section(
                vec![],
                super::linked_dwarf_section(name).into_bytes(),
                object::SectionKind::Debug,
            );
            object.append_section_data(index, &section.uncompressed_data().map_err(error)?, 1);
        }
        // The delivered ELF can drop its symbol table after this binding.
        // Store linked virtual addresses in the sidecar's absolute symbols.
        for symbol in file.symbols().filter(|symbol| {
            symbol.kind() == object::SymbolKind::Text
                && symbol.is_definition()
                && symbol.size() != 0
        }) {
            object.add_symbol(object::write::Symbol {
                name: symbol.name_bytes().map_err(error)?.to_vec(),
                value: symbol.address(),
                size: symbol.size(),
                kind: object::SymbolKind::Text,
                scope: object::SymbolScope::Compilation,
                weak: false,
                section: object::write::SymbolSection::Absolute,
                flags: object::SymbolFlags::None,
            });
        }
    }
    write_source_digests(&mut object, files)?;
    write_remarks_section(&mut object, remarks_section);
    let mut sections = write::Sections::new(write::EndianVec::new(gimli::LittleEndian));
    dwarf.write(&mut sections).map_err(error)?;
    rows.append(&mut sections.debug_line).map_err(error)?;
    sections.for_each(|id, section| {
        if !section.slice().is_empty() {
            let index = object.add_section(
                vec![],
                id.name().as_bytes().to_vec(),
                object::SectionKind::Debug,
            );
            object.append_section_data(index, section.slice(), 1);
        }
        Ok::<_, String>(())
    })?;
    super::detached::Identity::of(&file, image)
        .map_err(error)?
        .write_note(&mut object);
    object.write().map_err(error)
}

fn unit<'a>(
    units: impl IntoIterator<Item = DebugUnit<'a>>,
    files: &[DebugFile<'_>],
    mut section_address: impl FnMut(&CodeSection<'_>) -> Option<Address>,
) -> Result<(write::DwarfUnit, lines::Rows), String> {
    let encoding = gimli::Encoding {
        format: gimli::Format::Dwarf32,
        version: 5,
        address_size: 8,
    };
    let mut dwarf = write::DwarfUnit::new(encoding);
    let root = dwarf.unit.root();
    dwarf.unit.get_mut(root).set(
        gimli::DW_AT_name,
        AttributeValue::String(b"Hirsel".to_vec()),
    );
    dwarf.unit.get_mut(root).set(
        gimli::DW_AT_producer,
        AttributeValue::String(b"Hirsel".to_vec()),
    );
    let comp_dir = hirsel_core_ids::source::COMP_DIR.as_bytes().to_vec();
    dwarf.unit.get_mut(root).set(
        gimli::DW_AT_comp_dir,
        AttributeValue::String(comp_dir.clone()),
    );
    let mut lines = LineProgram::new(
        encoding,
        gimli::LineEncoding::default(),
        LineString::String(comp_dir),
        None,
        LineString::String(b"Hirsel".to_vec()),
        None,
    );
    let mut row_program = lines::Rows::new();
    let mut file_table = FileTable::new(files);
    let mut unit_ranges = Vec::new();
    let mut abstracts: FxHashMap<(String, String, Option<Position>), UnitEntryId> =
        FxHashMap::default();
    for product in units {
        let addresses = product
            .sections
            .iter()
            .map(&mut section_address)
            .collect::<Vec<_>>();
        for (section, &begin) in product.sections.iter().zip(&addresses) {
            if let Some(begin) = begin.filter(|_| section.size != 0) {
                unit_ranges.push(write::Range::StartLength {
                    begin,
                    length: section.size,
                });
            }
        }
        let address = |r: CodeRange| -> Result<Option<Address>, String> {
            let Some(&slot) = addresses.get(r.section as usize) else {
                return Err(format!("debug section index {} out of range", r.section));
            };
            let Some(base) = slot else {
                return Ok(None);
            };
            Ok(Some(match base {
                Address::Constant(base) => Address::Constant(
                    base.checked_add(r.begin)
                        .ok_or("debug constant address overflow")?,
                ),
                Address::Symbol { symbol, addend } => {
                    let delta =
                        i64::try_from(r.begin).map_err(|_| "debug symbol addend overflow")?;
                    Address::Symbol {
                        symbol,
                        addend: addend
                            .checked_add(delta)
                            .ok_or("debug symbol addend overflow")?,
                    }
                }
            }))
        };
        for sequence in &product.sequences {
            let r = sequence.range;
            if r.begin > r.end {
                return Err("debug line sequence range is inverted".into());
            }
            let Some(begin) = address(r)? else { continue };
            row_program.sequence(&mut lines, begin, sequence, |pos, lines| {
                file_table.position(pos, lines)
            })?;
        }
        let mut scopes = Vec::with_capacity(product.scopes.len());
        for (index, scope) in product.scopes.iter().enumerate() {
            let parent = match scope.parent {
                None => root,
                Some(id) => *scopes.get(id as usize).ok_or_else(|| {
                    format!("debug scope parent {id} out of range for scope {index}")
                })?,
            };
            let declaration = file_table.position(scope.declaration, &mut lines)?;
            let abstract_key = match scope.kind {
                ScopeKind::Function { linkage } if scope.ranges.is_empty() => {
                    Some((linkage.to_owned(), scope.name.to_owned(), declaration))
                }
                _ => None,
            };
            if let Some(id) = abstract_key.as_ref().and_then(|key| abstracts.get(key)) {
                scopes.push(*id);
                continue;
            }
            let tag = match scope.kind {
                ScopeKind::Function { .. } => gimli::DW_TAG_subprogram,
                ScopeKind::Inline => gimli::DW_TAG_inlined_subroutine,
            };
            let id = dwarf.unit.add(parent, tag);
            scopes.push(id);
            if let Some(key) = abstract_key {
                abstracts.insert(key, id);
                dwarf.unit.get_mut(id).set(
                    gimli::DW_AT_inline,
                    AttributeValue::Inline(gimli::DW_INL_inlined),
                );
            }
            let name = dwarf.strings.add(scope.name.as_bytes());
            dwarf
                .unit
                .get_mut(id)
                .set(gimli::DW_AT_name, AttributeValue::StringRef(name));
            if let ScopeKind::Function { linkage } = scope.kind {
                let linkage = dwarf.strings.add(linkage.as_bytes());
                dwarf.unit.get_mut(id).set(
                    gimli::DW_AT_linkage_name,
                    AttributeValue::StringRef(linkage),
                );
            }
            location(&mut dwarf.unit, id, declaration, false);
            location(
                &mut dwarf.unit,
                id,
                file_table.position(scope.call, &mut lines)?,
                true,
            );
            range(&mut dwarf.unit, id, &scope.ranges, address)?;
        }
        for (scope, id) in product.scopes.iter().zip(&scopes) {
            if let Some(origin) = scope.origin {
                let &target = scopes
                    .get(origin as usize)
                    .ok_or_else(|| format!("debug scope origin {origin} out of range"))?;
                dwarf.unit.get_mut(*id).set(
                    gimli::DW_AT_abstract_origin,
                    AttributeValue::UnitRef(target),
                );
            }
        }
    }
    if !unit_ranges.is_empty() {
        let ranges = dwarf.unit.ranges.add(write::RangeList(unit_ranges));
        dwarf
            .unit
            .get_mut(root)
            .set(gimli::DW_AT_ranges, AttributeValue::RangeListRef(ranges));
    }
    dwarf.unit.line_program = lines;
    Ok((dwarf, row_program))
}

#[cfg(test)]
mod tests;
