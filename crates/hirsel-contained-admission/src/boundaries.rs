use crate::{ImportRow, Lane};
use wasmparser::{BinaryReader, DataKind, Import, MemoryType, Operator, Parser, Payload, TypeRef};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Boundaries<'a> {
    pub imported: Option<PrivateMemory<'a>>,
    pub allocator: Option<Allocator<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PrivateMemory<'a> {
    pub namespace: &'a str,
    pub field: &'a str,
    pub initial: u32,
    pub maximum: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Allocator<'a> {
    pub heap_base: &'a str,
    pub start: u32,
    pub end: u64,
    pub alignment: u32,
    pub state_bytes: u32,
    pub slot: u32,
    pub place_inputs: bool,
    pub grow: bool,
}

impl PrivateMemory<'_> {
    pub(crate) fn check(self, imports: &mut Vec<Import<'_>>) -> Result<(), &'static str> {
        let index = imports
            .iter()
            .position(|i| matches!(i.ty, TypeRef::Memory(_)))
            .ok_or("missing declared memory import")?;
        let import = imports.remove(index);
        let TypeRef::Memory(ty) = import.ty else {
            return Err("invalid memory import");
        };
        if import.module != self.namespace
            || import.name != self.field
            || imports
                .iter()
                .any(|i| i.module == self.namespace && i.name == self.field)
            || ty.shared
            || ty.memory64
            || ty.page_size_log2.is_some()
            || u64::from(self.initial) < ty.initial
            || self.initial > self.maximum
            || self.maximum > 65536
            || ty.maximum.is_some_and(|max| u64::from(self.maximum) > max)
        {
            return Err("incompatible private memory import");
        }
        Ok(())
    }
}

impl Allocator<'_> {
    pub(crate) fn check<T>(
        self,
        rows: &[ImportRow<T>],
        memory: MemoryType,
        supplied: Option<PrivateMemory<'_>>,
        bytes: &[u8],
        loans: &str,
    ) -> Result<(), &'static str> {
        let ceiling = supplied.map_or(memory.maximum.unwrap_or(65536), |m| u64::from(m.maximum));
        if self.start == 0
            || !self.alignment.is_power_of_two()
            || self.alignment < 8
            || !self.start.is_multiple_of(self.alignment)
            || u64::from(self.start) >= self.end
            || self.end > ceiling * 65536
            || (self.place_inputs && !loans.is_empty())
        {
            return Err("invalid allocator region or placement");
        }
        let row = rows
            .get(self.slot as usize)
            .ok_or("missing allocator import")?;
        if row.lanes.params != [Lane::U32]
            || row.lanes.result != Some(Lane::U32)
            || row.lanes.requesting
            || row.lanes.state.is_some()
        {
            return Err("invalid allocator signature");
        }
        let invalid = "unproven allocator layout";
        for payload in Parser::new(0).parse_all(bytes) {
            if let Payload::DataSection(data) = payload.map_err(|_| invalid)? {
                for segment in data {
                    let segment = segment.map_err(|_| invalid)?;
                    if let DataKind::Active { offset_expr, .. } = segment.kind {
                        let mut ops = offset_expr.get_operators_reader();
                        let Operator::I32Const { value } = ops.read().map_err(|_| invalid)? else {
                            return Err(invalid);
                        };
                        if !matches!(ops.read(), Ok(Operator::End)) {
                            return Err(invalid);
                        }
                        let at = u64::from(value as u32);
                        if !segment.data.is_empty()
                            && at < self.end
                            && at + segment.data.len() as u64 > u64::from(self.start)
                        {
                            return Err("allocator overlaps active data");
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn leb(mut n: u32, dst: &mut Vec<u8>) {
    while n >= 128 {
        dst.push(n as u8 | 128);
        n >>= 7;
    }
    dst.push(n as u8);
}

fn section(id: u8, data: &[u8], dst: &mut Vec<u8>) -> Result<(), String> {
    dst.push(id);
    leb(
        u32::try_from(data.len()).map_err(|_| "private memory section too large")?,
        dst,
    );
    dst.extend(data);
    Ok(())
}

/// Only the memory's origin changes. It remains memory zero. All function
/// indices, instructions, globals, data segments and custom sections survive.
pub(crate) fn lower(
    bytes: &[u8],
    private: PrivateMemory<'_>,
    alias: Option<&str>,
) -> Result<Vec<u8>, String> {
    let mut dst = bytes[..8].to_vec();
    let mut memory = vec![1, 1];
    leb(private.initial, &mut memory);
    leb(private.maximum, &mut memory);
    let mut export = Vec::new();
    if let Some(name) = alias {
        leb(
            u32::try_from(name.len()).map_err(|_| "memory alias too long")?,
            &mut export,
        );
        export.extend(name.as_bytes());
        export.extend([2, 0]);
    }
    let invalid = |e: wasmparser::BinaryReaderError| e.to_string();
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload.map_err(invalid)?;
        let Some((id, range)) = payload.as_section() else {
            continue;
        };
        if id > 5 && !memory.is_empty() {
            section(5, &memory, &mut dst)?;
            memory.clear();
        }
        if id > 7 && !export.is_empty() {
            section(7, &[&[1][..], &export].concat(), &mut dst)?;
            export.clear();
        }
        let data = &bytes[range];
        match payload {
            Payload::ImportSection(imports) => {
                let mut functions = Vec::new();
                leb(imports.count() - 1, &mut functions);
                for import in imports.into_imports() {
                    let i = import.map_err(invalid)?;
                    if let TypeRef::Func(ty) = i.ty {
                        for name in [i.module, i.name] {
                            leb(name.len() as u32, &mut functions);
                            functions.extend(name.as_bytes());
                        }
                        functions.push(0);
                        leb(ty, &mut functions);
                    }
                }
                section(2, &functions, &mut dst)?;
            }
            Payload::ExportSection(_) if !export.is_empty() => {
                let mut reader = BinaryReader::new(data, 0);
                let mut entries = Vec::new();
                leb(reader.read_var_u32().map_err(invalid)? + 1, &mut entries);
                entries.extend(&data[reader.original_position()..]);
                entries.append(&mut export);
                section(7, &entries, &mut dst)?;
            }
            _ => section(id, data, &mut dst)?,
        }
    }
    if !memory.is_empty() {
        section(5, &memory, &mut dst)?;
    }
    if !export.is_empty() {
        section(7, &[&[1][..], &export].concat(), &mut dst)?;
    }
    Ok(dst)
}
