//! Runtime check of the actual bytes at the invocation address. The linker
//! independently checks the exact build tuple, RX extent and fixed binding.
use super::Entry;
use hirsel_core_ids::hex;
use hirsel_core_layout::Target;
use hirsel_core_net::protected::{Inventory, kit};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const RECEIPTS: &str = include_str!("../../../../../core/core/protected.qualified");
pub(super) const MAX_COMPONENT: u64 = 64 * 1024 * 1024;
type Digest = [u8; 32];
type Table<'a> = BTreeMap<(Digest, Digest, [&'a str; 4]), Digest>;

pub(super) fn parse<'a>(inventory: &Inventory, text: &'a str) -> Option<Table<'a>> {
    let mut table = Table::new();
    if text.is_empty() {
        return Some(table);
    }
    for line in text.strip_suffix('\n')?.split('\n') {
        let mut fields = line.split(' ');
        let id = hex::decode_lower_32(fields.next()?)?;
        let implementation = hex::decode_lower_32(fields.next()?)?;
        let tuple = [
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
        ];
        let digest = hex::decode_lower_32(fields.next()?)?;
        let current = hex::decode_lower_32(fields.next()?)?;
        let [engine, triple, cpu, profile] = tuple;
        let native = matches!(engine, "cranelift" | "llvm")
            && matches!(profile, "dev" | "speed" | "size")
            && Target::from_triple(triple).is_some_and(|t| t.cpu() == cpu);
        if (!native && tuple != ["eval", "coreir", "portable", "interpreted"])
            || fields.next().is_some()
            || !inventory.contains(&id)
            || inventory.sha256() != current
            || table.insert((id, implementation, tuple), digest).is_some()
        {
            return None;
        }
    }
    Some(table)
}

pub(super) fn receipts() -> Option<&'static Table<'static>> {
    static TABLE: OnceLock<Option<Table<'static>>> = OnceLock::new();
    TABLE.get_or_init(|| parse(kit()?, RECEIPTS)).as_ref()
}

/// The caller has validated the header and pins this whole immutable mapping
/// through the call. Cache only the kit records, never a successful address.
pub(super) unsafe fn matches(entry: *const Entry, table: &Table<'_>) -> bool {
    let Some(target) = Target::from_triple(hirsel_core_net::exec::HOST_TARGET) else {
        return false;
    };
    let row = unsafe { &*entry };
    let unit =
        unsafe { std::slice::from_raw_parts(entry.cast::<u8>(), row.component_length as usize) };
    let digest = ring::digest::digest(&ring::digest::SHA256, unit);
    ["cranelift", "llvm"].into_iter().any(|engine| {
        ["dev", "speed", "size"].into_iter().any(|profile| {
            let key = (
                row.contract_id,
                row.implementation_id,
                [engine, target.triple(), target.cpu(), profile],
            );
            table
                .get(&key)
                .is_some_and(|expected| digest.as_ref() == expected)
        })
    })
}
