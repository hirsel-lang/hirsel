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
