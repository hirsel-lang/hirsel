use std::collections::BTreeMap;
use std::ops::Range;

use object::{Object, ObjectSection, ObjectSymbol, ObjectSymbolTable};

use super::Symbol;

enum Target {
    Import(String),
    Resolver(u64),
}

/// The leading GOT jump in a classic x86-64 ELF linkage stub preserves RSP
/// and RBP. The instructions used for lazy binding can change the stack.
pub(super) fn jumps(
    file: &object::File<'_>,
    symbols: &[Symbol],
) -> Vec<(Range<u64>, Option<String>)> {
    if file.format() != object::BinaryFormat::Elf
        || file.architecture() != object::Architecture::X86_64
    {
        return Vec::new();
    }
    let Some(relocations) = file.dynamic_relocations() else {
        return Vec::new();
    };
    let dynamic = file.dynamic_symbol_table();
    let targets: BTreeMap<_, _> = relocations
        .filter_map(|(slot, relocation)| {
            let object::RelocationFlags::Elf { r_type } = relocation.flags() else {
                return None;
            };
            let target = match (r_type, relocation.target()) {
                (object::elf::R_X86_64_JUMP_SLOT, object::RelocationTarget::Symbol(index)) => {
                    let symbol = dynamic.as_ref()?.symbol_by_index(index).ok()?;
                    let name = symbol.name().ok().filter(|name| !name.is_empty())?;
                    Target::Import(format!("{name}@plt"))
                }
                (object::elf::R_X86_64_IRELATIVE, _) => {
                    Target::Resolver(u64::try_from(relocation.addend()).ok()?)
                }
                _ => return None,
            };
            Some((slot, target))
        })
        .collect();
    let mut jumps = Vec::new();
    for section_name in [".plt", ".iplt"] {
        let Some(section) = file.section_by_name(section_name) else {
            continue;
        };
        let Ok(bytes) = section.data() else {
            continue;
        };
        jumps.extend(
            bytes
                .as_chunks::<16>()
                .0
                .iter()
                .enumerate()
                .filter_map(|(index, bytes)| {
                    let [
                        0xff,
                        0x25,
                        displacement @ ..,
                        0x68,
                        _,
                        _,
                        _,
                        _,
                        0xe9,
                        _,
                        _,
                        _,
                        _,
                    ] = bytes
                    else {
                        return None;
                    };
                    let start = section.address().checked_add((index * 16) as u64)?;
                    let end = start.checked_add(6)?;
                    let slot = end.checked_add_signed(i32::from_le_bytes(*displacement).into())?;
                    let name = match (section_name, targets.get(&slot)?) {
                        (".plt", Target::Import(name)) => Some(name.clone()),
                        (".iplt", Target::Resolver(address)) => {
                            let end = symbols.partition_point(|symbol| symbol.start <= *address);
                            symbols[..end]
                                .last()
                                .filter(|symbol| symbol.start == *address)
                                .map(|symbol| format!("{}@iplt", symbol.name))
                        }
                        _ => return None,
                    };
                    Some((start..end, name))
                }),
        );
    }
    jumps
}
