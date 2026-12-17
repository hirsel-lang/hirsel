use hirsel_core_contained::compile::{CallGraph, ENGINE_FRAME_BYTES};
use object::{Architecture, BinaryFormat, Object as _, ObjectKind, ObjectSection as _};
use std::io;

const API_METHODS: usize = 9;
// Host contract for the caller and platform routines (allocator, memory
// intrinsics and math libcalls) outside the generated call graph.
const CALLER_RESERVE: u64 = 64 * 1024;

pub(super) fn check(object: &[u8], graph: &CallGraph) -> io::Result<u64> {
    let file = object::File::parse(object).map_err(io::Error::other)?;
    if file.kind() != ObjectKind::Relocatable || !file.is_64() || !file.is_little_endian() {
        return Err(io::Error::other(
            "expected a little-endian 64-bit native object",
        ));
    }
    let name = match (file.format(), file.architecture()) {
        (BinaryFormat::Elf, Architecture::X86_64 | Architecture::Aarch64) => ".llvm_stackmaps",
        (BinaryFormat::MachO, Architecture::Aarch64) => "__llvm_stackmaps",
        _ => return Err(io::Error::other("unsupported native stack map target")),
    };
    let mut maps = None;
    for section in file.sections() {
        if section.name().map_err(io::Error::other)? == name
            && maps
                .replace(section.data().map_err(io::Error::other)?)
                .is_some()
        {
            return Err(io::Error::other("duplicate native stack map section"));
        }
    }
    let data = maps.ok_or_else(|| io::Error::other("missing native stack map section"))?;
    let count = graph.functions();
    let mut frames = vec![None; count + API_METHODS + 1];
    read_maps(data, &mut frames)?;
    let (functions, api) = frames.split_at(count);
    let bytes = graph.native_stack(functions).map_err(io::Error::other)?;
    let mut total = bytes.checked_add(CALLER_RESERVE);
    // Include all wrappers, even if one calls another. Only the constant
    // pointer accessor can omit its marker.
    for (index, &frame) in api.iter().enumerate() {
        let frame = match frame {
            Some(size) => size,
            None if index == API_METHODS => 0,
            None => {
                return Err(io::Error::other(format!(
                    "missing native stack map for API method {index}"
                )));
            }
        };
        total = total
            .and_then(|n| n.checked_add(frame))
            .and_then(|n| n.checked_add(ENGINE_FRAME_BYTES));
    }
    total.ok_or_else(|| io::Error::other("native compute stack size overflow"))
}

// LLVM v3 with one operand-free entry marker per function. The address
// field is relocated at final link. The marker ID binds each frame to the
// graph independently of symbol spelling and machine function order.
fn read_maps(data: &[u8], frames: &mut [Option<u64>]) -> io::Result<()> {
    let invalid = || io::Error::other("invalid native compute stack map");
    let (header, body) = data.split_first_chunk::<16>().ok_or_else(invalid)?;
    let count = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    let (rows, tail) = body.as_chunks::<24>();
    if header[..4] != [3, 0, 0, 0]
        || header[8..12] != [0; 4]
        || header[12..] != header[4..8]
        || count > frames.len()
        || !tail.is_empty()
        || rows.len() != count * 2
    {
        return Err(invalid());
    }
    let (functions, records) = rows.split_at(count);
    for (function, record) in functions.iter().zip(records) {
        if function[16..] != 1u64.to_le_bytes() || record[12..] != [0; 12] {
            return Err(invalid());
        }
        let id = u64::from_le_bytes(record[..8].try_into().unwrap());
        let size = u64::from_le_bytes(function[8..16].try_into().unwrap());
        if size == u64::MAX {
            return Err(io::Error::other(format!("dynamic native stack frame {id}")));
        }
        let slot = frames
            .get_mut(usize::try_from(id).map_err(|_| invalid())?)
            .ok_or_else(invalid)?;
        if slot.replace(size).is_some() {
            return Err(io::Error::other(format!(
                "duplicate native stack map ID {id}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_contained::{admission::ExternalKind, compile::check_compute_exports};
    use object::{Endianness, SectionKind, write::Object};

    fn graph() -> CallGraph {
        // run (f0) calls through a one-entry table to f1. f2 has no callers.
        let wasm = b"\0asm\x01\0\0\0\
            \x01\x04\x01\x60\0\0\
            \x03\x04\x03\0\0\0\
            \x04\x05\x01\x70\x01\x01\x01\
            \x05\x04\x01\x01\x01\x01\
            \x07\x07\x01\x03run\0\0\
            \x09\x07\x01\0\x41\0\x0b\x01\x01\
            \x0a\x0f\x03\x07\0\x41\0\x11\0\0\x0b\x02\0\x0b\x02\0\x0b";
        check_compute_exports(wasm, 1, &[("run", ExternalKind::Func, &[], &[])]).unwrap()
    }

    fn object(format: BinaryFormat, sections: &[&[u8]]) -> Vec<u8> {
        let (arch, segment, name) = match format {
            BinaryFormat::Elf => (Architecture::X86_64, "", ".llvm_stackmaps"),
            BinaryFormat::MachO => (
                Architecture::Aarch64,
                "__LLVM_STACKMAPS",
                "__llvm_stackmaps",
            ),
            _ => unreachable!(),
        };
        let mut file = Object::new(format, arch, Endianness::Little);
        for data in sections {
            let section = file.add_section(segment.into(), name.into(), SectionKind::ReadOnlyData);
            file.append_section_data(section, data, 8);
        }
        file.write().unwrap()
    }

    fn maps(entries: &[(u64, u64)]) -> Vec<u8> {
        let count = entries.len() as u32;
        let mut data: Vec<_> = [3, count, 0, count]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        for &(_, frame) in entries {
            data.extend([0, frame, 1].into_iter().flat_map(u64::to_le_bytes));
        }
        for &(id, _) in entries {
            data.extend([id, 4, 0].into_iter().flat_map(u64::to_le_bytes));
        }
        data
    }

    fn entries() -> Vec<(u64, u64)> {
        let mut entries = vec![(1, 176), (0, 0)];
        entries.extend((3..=11).map(|id| (id, 32)));
        entries
    }

    #[test]
    fn charges_indirect_calls_wrappers_and_optional_accessor_on_both_targets() {
        let graph = graph();
        let mut entries = entries();
        let expected = 65536 + 12 * 672 + 16 + 176 + 9 * 32;
        for format in [BinaryFormat::Elf, BinaryFormat::MachO] {
            let image = object(format, &[&maps(&entries)]);
            assert_eq!(check(&image, &graph).unwrap(), expected);
            entries.push((12, 48));
            let image = object(format, &[&maps(&entries)]);
            assert_eq!(check(&image, &graph).unwrap(), expected + 48);
            entries.pop();
        }
    }

    #[test]
    fn refuses_missing_ambiguous_dynamic_or_overflowing_frames() {
        let graph = graph();
        let refused = |sections: &[&[u8]]| {
            check(&object(BinaryFormat::Elf, sections), &graph)
                .unwrap_err()
                .to_string()
        };
        let entries = entries();
        let data = maps(&entries);
        assert!(refused(&[]).contains("missing native stack map section"));
        assert!(refused(&[&data, &data]).contains("duplicate native stack map section"));
        assert!(refused(&[&maps(&entries[1..])]).contains("function 1"));
        assert!(refused(&[&maps(&entries[..10])]).contains("API method 8"));
        for (extra, message) in [
            ((1, 1), "duplicate"),
            ((13, 1), "invalid"),
            ((12, u64::MAX), "dynamic"),
            ((12, u64::MAX - 1), "overflow"),
        ] {
            let mut rows = entries.clone();
            rows.push(extra);
            assert!(refused(&[&maps(&rows)]).contains(message));
        }
    }

    #[test]
    fn refuses_malformed_stack_map_tables_and_record_layouts() {
        let data = maps(&entries());
        let graph = graph();
        let invalid = |maps: &[u8]| {
            check(&object(BinaryFormat::MachO, &[maps]), &graph)
                .unwrap_err()
                .to_string()
        };
        let first = 16 + 11 * 24;
        for at in [
            0,
            1,
            4,
            8,
            12,
            32,
            first + 12,
            first + 14,
            first + 18,
            first + 20,
        ] {
            let mut bad = data.clone();
            bad[at] ^= 1;
            assert!(invalid(&bad).contains("invalid"), "byte {at}");
        }
        assert!(invalid(&data[..15]).contains("invalid"));
        assert!(invalid(&data[..data.len() - 1]).contains("invalid"));
        assert!(invalid(&[data, vec![0; 24]].concat()).contains("invalid"));
    }
}
