use super::*;
use object::{Object as _, ObjectSection as _, ObjectSymbol as _};

fn unit_record(symbol: &'static str, linkage: &'static str, line: u64) -> DebugUnit<'static> {
    let declaration = Some(SourcePosition {
        file: 0,
        line: line - 1,
        column: 1,
    });
    DebugUnit {
        sections: vec![CodeSection { symbol, size: 8 }],
        sequences: vec![LineSequence {
            range: CodeRange {
                section: 0,
                begin: 0,
                end: 8,
            },
            rows: vec![
                LineRow {
                    offset: 0,
                    position: Some(SourcePosition {
                        file: 0,
                        line,
                        column: 2,
                    }),
                },
                LineRow {
                    offset: 2,
                    position: None,
                },
                LineRow {
                    offset: 4,
                    position: Some(SourcePosition {
                        file: 0,
                        line,
                        column: 4,
                    }),
                },
            ],
        }],
        scopes: vec![
            DebugScope {
                parent: None,
                origin: None,
                kind: ScopeKind::Function {
                    linkage: "hprivate1",
                },
                name: "f",
                declaration,
                call: None,
                ranges: vec![],
            },
            DebugScope {
                parent: None,
                origin: None,
                kind: ScopeKind::Function {
                    linkage: "hprivate2",
                },
                name: "f",
                declaration,
                call: None,
                ranges: vec![],
            },
            DebugScope {
                parent: None,
                origin: Some(0),
                kind: ScopeKind::Function { linkage },
                name: "worker",
                declaration,
                call: None,
                ranges: vec![CodeRange {
                    section: 0,
                    begin: 0,
                    end: 8,
                }],
            },
            DebugScope {
                parent: Some(2),
                origin: Some(1),
                kind: ScopeKind::Inline,
                name: "f",
                declaration,
                call: Some(SourcePosition {
                    file: 0,
                    line,
                    column: 4,
                }),
                ranges: vec![CodeRange {
                    section: 0,
                    begin: 4,
                    end: 8,
                }],
            },
        ],
    }
}

fn linked_image(architecture: object::Architecture, symbols: [&str; 2]) -> Vec<u8> {
    let mut image = debug_object(architecture);
    let text = image.section_id(object::write::StandardSection::Text);
    image.append_section_data(text, &[0; 0x110], 1);
    for (i, symbol) in symbols.into_iter().enumerate() {
        image.add_symbol(object::write::Symbol {
            name: symbol.as_bytes().to_vec(),
            value: (i as u64 + 1) * 0x80,
            size: 8,
            kind: object::SymbolKind::Text,
            scope: object::SymbolScope::Linkage,
            weak: false,
            section: object::write::SymbolSection::Section(text),
            flags: object::SymbolFlags::None,
        });
    }
    image.write().unwrap()
}

#[test]
fn link_rebinds_rows_and_inline_calls_from_physical_records() {
    let files = [DebugFile {
        path: "/a/source.hirsel",
        digest: Some(ContentHash([0x33; 32])),
    }];
    for (target, detached) in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"]
        .into_iter()
        .flat_map(|target| [(target, false), (target, true)])
    {
        for line in [4u64, 6u64] {
            let first = unit_record("__hirsel_debug_1", "hworker1", line);
            let second = unit_record("__hirsel_debug_2", "hworker2", line);
            let remarks = serde_json::to_vec(&serde_json::json!([[
                "app@1/main/f",
                "hprivate1",
                "/a/source.hirsel",
                line,
                4,
                "bounds_check",
                "elided",
                1,
                null
            ]]))
            .unwrap();
            let bytes = if detached {
                let architecture = if target.starts_with("x86_64") {
                    object::Architecture::X86_64
                } else {
                    object::Architecture::Aarch64
                };
                let image = linked_image(architecture, ["__hirsel_debug_1", "__hirsel_debug_2"]);
                bind_linked([first, second], &files, Some(&remarks), &image)
            } else {
                bind([first, second], &files, Some(&remarks), target)
            }
            .unwrap();
            let file = object::File::parse(bytes.as_slice()).unwrap();
            assert!(file.section_by_name(".text").is_none());
            let remarks_sec = file
                .section_by_name(hirsel_observation_format::CODEGEN_REMARK_SECTION)
                .unwrap();
            assert_eq!(remarks_sec.data().unwrap(), remarks.as_slice());
            let digests_sec = file
                .section_by_name(hirsel_observation_format::SOURCE_DIGEST_SECTION)
                .unwrap();
            assert_eq!(
                serde_json::from_slice::<std::collections::BTreeMap<String, ContentHash>>(
                    digests_sec.data().unwrap()
                )
                .unwrap(),
                std::collections::BTreeMap::from([(
                    "/a/source.hirsel".into(),
                    ContentHash([0x33; 32]),
                )])
            );
            assert_eq!(
                super::super::source_positions(&bytes).unwrap(),
                [
                    ("/a/source.hirsel".into(), line as u32, 2),
                    ("/a/source.hirsel".into(), line as u32, 4),
                    ("/a/source.hirsel".into(), line as u32, 2),
                    ("/a/source.hirsel".into(), line as u32, 4),
                ]
            );
            let sections = gimli::DwarfSections::load(|id| -> Result<Vec<u8>, String> {
                let Some(section) = file.section_by_name(id.name()) else {
                    return Ok(vec![]);
                };
                let mut bytes = section.data().unwrap().to_vec();
                for (offset, relocation) in section.relocations() {
                    let value = match relocation.target() {
                        object::RelocationTarget::Symbol(id) => {
                            let symbol = file.symbol_by_index(id).unwrap();
                            match symbol.name().unwrap() {
                                "__hirsel_debug_1" => 0x80,
                                "__hirsel_debug_2" => 0x100,
                                _ => symbol.address(),
                            }
                        }
                        object::RelocationTarget::Section(_) => 0,
                        _ => panic!("unexpected debug relocation target"),
                    }
                    .wrapping_add_signed(relocation.addend());
                    let at = offset as usize;
                    let n = relocation.size() as usize / 8;
                    bytes[at..at + n].copy_from_slice(&value.to_le_bytes()[..n]);
                }
                Ok(bytes)
            })
            .unwrap();
            let dwarf = sections.borrow(|b| gimli::EndianSlice::new(b, gimli::LittleEndian));
            let mut units = dwarf.units();
            let unit = dwarf.unit(units.next().unwrap().unwrap()).unwrap();
            assert!(
                units.next().unwrap().is_none(),
                "one CU across all body units"
            );
            let mut rows = unit.line_program.clone().unwrap().rows();
            for base in [0x80, 0x100] {
                for (offset, expected_line, expected_col, statement) in
                    [(0, line, 2, true), (2, 0, 0, false), (4, line, 4, true)]
                {
                    let (header, row) = rows.next_row().unwrap().unwrap();
                    let path = dwarf
                        .attr_string(&unit, row.file(header).unwrap().path_name())
                        .unwrap();
                    assert_eq!(path.to_string_lossy(), "/a/source.hirsel");
                    assert!(!row.end_sequence());
                    assert_eq!(row.address(), base + offset);
                    assert_eq!(row.line().map_or(0, |line| line.get()), expected_line);
                    assert_eq!(
                        row.column(),
                        std::num::NonZeroU64::new(expected_col)
                            .map_or(gimli::ColumnType::LeftEdge, gimli::ColumnType::Column)
                    );
                    assert_eq!(row.is_stmt(), statement);
                }
                let (_, end) = rows.next_row().unwrap().unwrap();
                assert!(end.end_sequence());
                assert_eq!(end.address(), base + 8);
            }
            assert!(rows.next_row().unwrap().is_none());
            let mut entries = unit.entries();
            let mut abstracts = 0;
            let mut inlines = 0;
            while let Some(entry) = entries.next_dfs().unwrap() {
                if entry.attr_value(gimli::DW_AT_inline).is_some() {
                    abstracts += 1;
                }
                if entry.tag() == gimli::DW_TAG_inlined_subroutine {
                    inlines += 1;
                    assert_eq!(
                        entry
                            .attr_value(gimli::DW_AT_call_line)
                            .unwrap()
                            .udata_value(),
                        Some(line)
                    );
                    assert_eq!(
                        entry
                            .attr_value(gimli::DW_AT_call_column)
                            .unwrap()
                            .udata_value(),
                        Some(4)
                    );
                    let Some(gimli::AttributeValue::UnitRef(origin)) =
                        entry.attr_value(gimli::DW_AT_abstract_origin)
                    else {
                        panic!("missing abstract origin")
                    };
                    let origin = unit.entry(origin).unwrap();
                    let name = dwarf
                        .attr_string(&unit, origin.attr_value(gimli::DW_AT_linkage_name).unwrap())
                        .unwrap();
                    assert_eq!(
                        name.to_string_lossy(),
                        "hprivate2",
                        "same source/name must not conflate workers"
                    );
                    assert!(entry.attr_value(gimli::DW_AT_ranges).is_some());
                }
            }
            assert_eq!(abstracts, 2, "abstract scopes deduplicate across objects");
            assert_eq!(inlines, 2);
        }
    }
}

#[test]
fn malformed_physical_debug_records_are_rejected() {
    let files = [DebugFile {
        path: "/a/source.hirsel",
        digest: None,
    }];
    let target = "x86_64-unknown-linux-gnu";

    let bad_file = DebugUnit {
        sections: vec![CodeSection {
            symbol: "__hirsel_debug_1",
            size: 8,
        }],
        sequences: vec![LineSequence {
            range: CodeRange {
                section: 0,
                begin: 0,
                end: 8,
            },
            rows: vec![LineRow {
                offset: 0,
                position: Some(SourcePosition {
                    file: 1,
                    line: 1,
                    column: 1,
                }),
            }],
        }],
        scopes: vec![],
    };
    assert!(bind([bad_file], &files, None, target).is_err());

    let bad_section = DebugUnit {
        sections: vec![CodeSection {
            symbol: "__hirsel_debug_1",
            size: 8,
        }],
        sequences: vec![LineSequence {
            range: CodeRange {
                section: 1,
                begin: 0,
                end: 8,
            },
            rows: vec![],
        }],
        scopes: vec![],
    };
    assert!(bind([bad_section], &files, None, target).is_err());

    let inverted_range = DebugUnit {
        sections: vec![CodeSection {
            symbol: "__hirsel_debug_1",
            size: 8,
        }],
        sequences: vec![LineSequence {
            range: CodeRange {
                section: 0,
                begin: 8,
                end: 4,
            },
            rows: vec![],
        }],
        scopes: vec![],
    };
    assert!(bind([inverted_range], &files, None, target).is_err());

    let non_monotonic_rows = DebugUnit {
        sections: vec![CodeSection {
            symbol: "__hirsel_debug_1",
            size: 8,
        }],
        sequences: vec![LineSequence {
            range: CodeRange {
                section: 0,
                begin: 0,
                end: 8,
            },
            rows: vec![
                LineRow {
                    offset: 4,
                    position: None,
                },
                LineRow {
                    offset: 2,
                    position: None,
                },
            ],
        }],
        scopes: vec![],
    };
    assert!(bind([non_monotonic_rows], &files, None, target).is_err());

    let bad_parent = DebugUnit {
        sections: vec![CodeSection {
            symbol: "__hirsel_debug_1",
            size: 8,
        }],
        sequences: vec![],
        scopes: vec![DebugScope {
            parent: Some(0),
            origin: None,
            kind: ScopeKind::Inline,
            name: "cycle",
            declaration: None,
            call: None,
            ranges: vec![],
        }],
    };
    assert!(bind([bad_parent], &files, None, target).is_err());

    let bad_origin = DebugUnit {
        sections: vec![CodeSection {
            symbol: "__hirsel_debug_1",
            size: 8,
        }],
        sequences: vec![],
        scopes: vec![DebugScope {
            parent: None,
            origin: Some(3),
            kind: ScopeKind::Inline,
            name: "dangling",
            declaration: None,
            call: None,
            ranges: vec![],
        }],
    };
    assert!(bind([bad_origin], &files, None, target).is_err());
}

#[test]
fn streamed_rows_match_the_complete_gimli_line_program() {
    use gimli::write::{DebugLine, EndianVec, LineStringTable, StringTable};
    let encoding = gimli::Encoding {
        format: gimli::Format::Dwarf32,
        version: 5,
        address_size: 8,
    };
    let mut header = LineProgram::new(
        encoding,
        gimli::LineEncoding::default(),
        LineString::String(vec![]),
        None,
        LineString::String(b"Hirsel".to_vec()),
        None,
    );
    let files: Vec<_> = (0..140)
        .map(|i| {
            header.add_file(
                LineString::String(format!("file{i}").into_bytes()),
                header.default_directory(),
                None,
            )
        })
        .collect();
    let mut oracle = header.clone();
    let mut rows = lines::Rows::new();
    for n in 0..3 {
        let mut offset = 5;
        let sequence = LineSequence {
            rows: (0..2400)
                .map(|i| {
                    offset += [0, 1, 15, 17, 18, 33, 35, 513][i % 8];
                    LineRow {
                        offset,
                        position: (i % 5 != 0).then_some(SourcePosition {
                            file: (i % files.len()) as u32,
                            line: 1000 + u64::from(((i as u32) % 19) * (1 + (i as u32) % 9)),
                            column: u64::from((i as u32) % 80),
                        }),
                    }
                })
                .collect(),
            range: CodeRange {
                section: 0,
                begin: 5,
                end: offset + 40,
            },
        };
        let begin = Address::Constant(0x500000 + n * 0x100000);
        let locate = |pos: Option<SourcePosition>| {
            pos.map(|pos| Position {
                file: files[pos.file as usize],
                line: pos.line,
                column: pos.column,
            })
        };
        rows.sequence(&mut header, begin, &sequence, |pos, _| Ok(locate(pos)))
            .unwrap();
        oracle.begin_sequence(Some(begin));
        for row in &sequence.rows {
            let target = oracle.row();
            target.address_offset = row.offset - sequence.range.begin;
            if let Some(p) = locate(row.position) {
                target.file = p.file;
                target.line = p.line;
                target.column = p.column;
                target.is_statement = true;
            } else {
                target.line = 0;
                target.column = 0;
                target.is_statement = false;
            }
            oracle.generate_row();
        }
        oracle.end_sequence(sequence.range.end - sequence.range.begin);
    }
    let write = |program: LineProgram| {
        let mut section = DebugLine(EndianVec::new(gimli::LittleEndian));
        program
            .write(
                &mut section,
                encoding,
                &mut LineStringTable::default(),
                &mut StringTable::default(),
            )
            .unwrap();
        section
    };
    let mut streamed = write(header);
    rows.append(&mut streamed).unwrap();
    assert_eq!(streamed.slice(), write(oracle).slice());
}
