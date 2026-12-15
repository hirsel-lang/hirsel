use super::{Reader, Writer};
use hirsel_core_ids::{Allocator, Instances, PrivateMemory, WasmBinding};

pub(super) fn read(input: &mut Reader<'_>) -> Result<WasmBinding, String> {
    let mut binding = WasmBinding::default();
    binding.instances = match input.number(2)? {
        0 => Instances::Task,
        1 => Instances::PerCall,
        _ => Instances::Owned,
    };
    binding.memory = input.text()?.into();
    binding.initialize = input.text()?.into();
    binding.loans = input.text()?.into();
    for _ in 0..input.count()? {
        let key = input.text()?;
        let value = input.text()?;
        if key.is_empty()
            || value.is_empty()
            || binding
                .exports
                .last()
                .is_some_and(|(prev, _)| prev.as_str() >= key)
        {
            return Err("invalid Wasm export map".into());
        }
        binding.exports.push((key.into(), value.into()));
    }
    use hirsel_core_ids::{ByteResult, PackedLayout};
    for _ in 0..input.count()? {
        let key = input.text()?;
        if key.is_empty()
            || binding
                .byte_results
                .last()
                .is_some_and(|(prev, _)| prev.as_str() >= key)
        {
            return Err("invalid Wasm byte result map".into());
        }
        let layout = match input.number(1)? {
            0 => PackedLayout::OffsetLow,
            _ => PackedLayout::LengthLow,
        };
        let max_bytes = input.number(u32::MAX.into())? as u32;
        binding
            .byte_results
            .push((key.into(), ByteResult { layout, max_bytes }));
    }

    if input.number(1)? != 0 {
        binding.imported_memory = Some(PrivateMemory {
            namespace: input.text()?.into(),
            field: input.text()?.into(),
            initial: input.number(u32::MAX.into())? as u32,
            maximum: input.number(u32::MAX.into())? as u32,
        });
    }
    if input.number(1)? != 0 {
        let a = Allocator {
            slot: input.number(u32::MAX.into())? as u32,
            heap_base: input.text()?.into(),
            start: input.number(u32::MAX.into())? as u32,
            end: input.number(1u64 << 32)?,
            alignment: input.number(u32::MAX.into())? as u32,
            place_inputs: input.number(1)? != 0,
            grow: input.number(1)? != 0,
        };
        if a.place_inputs && !binding.loans.is_empty() {
            return Err("conflicting loan allocators".into());
        }
        binding.host_allocator = Some(a);
    }
    if binding == WasmBinding::default() {
        return Err("redundant Wasm binding".into());
    }
    Ok(binding)
}

pub(super) fn write(out: &mut Writer, binding: &WasmBinding) {
    out.number(binding.instances as usize);
    out.text(&binding.memory);
    out.text(&binding.initialize);
    out.text(&binding.loans);
    out.number(binding.exports.len());
    for (key, value) in &binding.exports {
        out.text(key);
        out.text(value);
    }
    out.number(binding.byte_results.len());
    for (key, result) in &binding.byte_results {
        out.text(key);
        out.number(result.layout as usize);
        out.number(result.max_bytes as usize);
    }

    out.number(usize::from(binding.imported_memory.is_some()));
    if let Some(m) = &binding.imported_memory {
        out.text(&m.namespace);
        out.text(&m.field);
        out.number(m.initial as usize);
        out.number(m.maximum as usize);
    }
    out.number(usize::from(binding.host_allocator.is_some()));
    if let Some(a) = &binding.host_allocator {
        out.number(a.slot as usize);
        out.text(&a.heap_base);
        out.number(a.start as usize);
        out.number(a.end as usize);
        out.number(a.alignment as usize);
        out.number(usize::from(a.place_inputs));
        out.number(usize::from(a.grow));
    }
}
