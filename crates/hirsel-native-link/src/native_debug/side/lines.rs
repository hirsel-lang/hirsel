use super::{LineSequence, Position, SourcePosition};
use gimli::LittleEndian;
use gimli::write::{Address, DebugLine, EndianVec, FileId, LineProgram, Writer};
use rustc_hash::FxHashMap;

pub(super) struct Rows {
    bytes: EndianVec<LittleEndian>,
    symbols: Vec<(usize, Address)>,
    files: FxHashMap<FileId, u64>,
}

impl Rows {
    pub(super) fn new() -> Self {
        Self {
            bytes: EndianVec::new(LittleEndian),
            symbols: Vec::new(),
            files: FxHashMap::default(),
        }
    }

    pub(super) fn sequence(
        &mut self,
        lines: &mut LineProgram,
        begin: Address,
        sequence: &LineSequence,
        mut position: impl FnMut(
            Option<SourcePosition>,
            &mut LineProgram,
        ) -> Result<Option<Position>, String>,
    ) -> Result<(), String> {
        if sequence.range.begin > sequence.range.end {
            return Err("debug line sequence range is inverted".into());
        }
        let span = sequence.range.end - sequence.range.begin;
        if lines.is_empty() {
            // This also makes gimli emit DW_AT_stmt_list for a rows-only CU.
            lines.set_address(begin);
        } else {
            self.bytes
                .write(&[0, 9, gimli::DW_LNE_set_address.0])
                .map_err(super::error)?;
            match begin {
                Address::Constant(base) => self.bytes.write_u64(base).map_err(super::error)?,
                Address::Symbol { .. } => self.symbols.push((self.bytes.len(), begin)),
            }
        }
        let (mut offset, mut line, mut column, mut file, mut statement) = (0, 1, 0, 1, true);
        for row in &sequence.rows {
            if row.offset < sequence.range.begin || row.offset > sequence.range.end {
                return Err("debug line row offset lies outside its sequence range".into());
            }
            let at = row.offset - sequence.range.begin;
            if at < offset {
                return Err("debug line row offsets are not monotonic".into());
            }
            let position = position(row.position, lines)?;
            if statement != position.is_some() {
                self.bytes
                    .write_u8(gimli::DW_LNS_negate_stmt.0)
                    .map_err(super::error)?;
                statement = position.is_some();
            }
            let mut next = (0, 0);
            if let Some(p) = position {
                if !self.files.contains_key(&p.file) {
                    self.files.extend(
                        lines
                            .files()
                            .enumerate()
                            .skip(self.files.len())
                            .map(|(i, (id, _, _))| (id, i as u64)),
                    );
                }
                let next_file = self.files[&p.file];
                if next_file != file {
                    self.bytes
                        .write_u8(gimli::DW_LNS_set_file.0)
                        .map_err(super::error)?;
                    self.bytes.write_uleb128(next_file).map_err(super::error)?;
                    file = next_file;
                }
                next = (p.line, p.column);
            }
            if next.1 != column {
                self.bytes
                    .write_u8(gimli::DW_LNS_set_column.0)
                    .map_err(super::error)?;
                self.bytes.write_uleb128(next.1).map_err(super::error)?;
                column = next.1;
            }
            self.row(at - offset, next.0 as i64 - line as i64)
                .map_err(super::error)?;
            line = next.0;
            offset = at;
        }
        self.advance(span - offset).map_err(super::error)?;
        self.bytes
            .write(&[0, 1, gimli::DW_LNE_end_sequence.0])
            .map_err(super::error)
    }

    fn row(&mut self, mut advance: u64, delta: i64) -> gimli::write::Result<()> {
        let encoding = gimli::LineEncoding::default();
        let base = 13; // The first special opcode after DW_LNS_set_isa.
        let range = u64::from(encoding.line_range);
        let zero = base + (-i64::from(encoding.line_base)) as u64;
        let relative = delta - i64::from(encoding.line_base);
        let mut opcode = if (0..range as i64).contains(&relative) {
            base + relative as u64
        } else {
            self.bytes.write_u8(gimli::DW_LNS_advance_line.0)?;
            self.bytes.write_sleb128(delta)?;
            zero
        };
        let limit = (255 - opcode) / range;
        if advance > limit {
            let constant = (255 - base) / range;
            if (constant..=constant + limit).contains(&advance) {
                self.bytes.write_u8(gimli::DW_LNS_const_add_pc.0)?;
                advance -= constant;
            } else {
                self.advance(advance)?;
                advance = 0;
            }
        }
        opcode += advance * range;
        self.bytes.write_u8(if opcode == zero {
            gimli::DW_LNS_copy.0
        } else {
            opcode as u8
        })
    }

    fn advance(&mut self, delta: u64) -> gimli::write::Result<()> {
        if delta != 0 {
            self.bytes.write_u8(gimli::DW_LNS_advance_pc.0)?;
            self.bytes.write_uleb128(delta)?;
        }
        Ok(())
    }

    pub(super) fn append(self, section: &mut DebugLine<impl Writer>) -> gimli::write::Result<()> {
        if self.bytes.len() == 0 {
            return Ok(());
        }
        let bytes = self.bytes.slice();
        let mut start = 0;
        for (offset, address) in self.symbols {
            section.write(&bytes[start..offset])?;
            section.write_address(address, 8)?;
            start = offset;
        }
        section.write(&bytes[start..])?;
        let length = (section.len() - 4) as u64;
        section.write_udata_at(0, length, 4)
    }
}
