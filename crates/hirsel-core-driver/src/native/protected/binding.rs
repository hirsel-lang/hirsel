use super::*;
use hirsel_core_ids::native_import::hirsel_core_protected_invoke;
use hirsel_core_ir::wf::private_kernel::{CALL_PREFIX, ROW_PREFIX};
use object::{Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget, elf};

const HOST: &str = hirsel_core_protected_invoke.name();
pub(crate) type Sites = BTreeMap<(String, u64), String>;

fn supported(target: Target) -> bool {
    match target {
        Target::X86_64Linux => true,
        Target::Aarch64Linux
        | Target::Aarch64Darwin
        | Target::Aarch64Ios
        | Target::Aarch64IosSim => false,
    }
}

pub(crate) fn required(
    members: &[super::super::link_input::Member],
    target: Target,
) -> Result<Sites, String> {
    let mut sites = Sites::new();
    if RECEIPTS.is_empty() {
        return Ok(sites);
    }
    for bytes in members {
        scan(bytes, target, &mut sites)?;
    }
    if !sites.is_empty() && !supported(target) {
        return Err("unsupported protected call binding".into());
    }
    Ok(sites)
}

fn scan(bytes: &[u8], target: Target, sites: &mut Sites) -> Result<(), String> {
    let file = object::File::parse(bytes).map_err(|e| e.to_string())?;
    let mut imports = BTreeMap::new();
    for symbol in file.symbols() {
        let Some(name) = symbol
            .name()
            .ok()
            .and_then(|s| s.strip_prefix(target.symbol_prefix()))
        else {
            continue;
        };
        if name.starts_with(ROW_PREFIX) || (name == HOST && !symbol.is_undefined()) {
            return Err("application defines protected component or host".into());
        }
        if let Some(id) = name.strip_prefix(CALL_PREFIX) {
            if !symbol.is_undefined()
                || symbol.is_weak()
                || id.len() != 128
                || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            {
                return Err("invalid protected call import".into());
            }
            imports.insert(symbol.index().0, format!("{ROW_PREFIX}{id}"));
        }
    }
    if imports.is_empty() {
        return Ok(());
    }
    let mut used = BTreeSet::new();
    for section in file.sections() {
        for (at, reloc) in section.relocations() {
            let RelocationTarget::Symbol(index) = reloc.target() else {
                continue;
            };
            let Some(name) = imports.get(&index.0) else {
                continue;
            };
            let bad = "invalid protected call relocation";
            if section.kind() != object::SectionKind::Text {
                return Err(bad.into());
            }
            let (site, width) = instruction(
                target,
                file.architecture(),
                at,
                &reloc,
                section.data().map_err(|e| e.to_string())?,
            )?;
            let key = owner(&file, target, &section, site, width)?;
            if sites.insert(key, name.clone()).is_some() {
                return Err("ambiguous protected caller".into());
            }
            used.insert(index.0);
        }
    }
    if used.len() != imports.len() {
        return Err("unreferenced protected import".into());
    }
    Ok(())
}

fn instruction(
    target: Target,
    arch: object::Architecture,
    at: u64,
    reloc: &object::Relocation,
    data: &[u8],
) -> Result<(u64, u64), &'static str> {
    use object::Architecture::{Aarch64, X86_64};
    let bad = "invalid protected call relocation";
    let valid = match target {
        Target::X86_64Linux => {
            let site = at.checked_sub(1).ok_or(bad)?;
            return (arch == X86_64
                && reloc.addend() == -4
                && matches!(
                    reloc.flags(),
                    RelocationFlags::Elf {
                        r_type: elf::R_X86_64_PLT32 | elf::R_X86_64_PC32
                    }
                )
                && data.get(site as usize) == Some(&0xe8))
            .then_some((site, 5))
            .ok_or(bad);
        }
        Target::Aarch64Linux => matches!(
            reloc.flags(),
            RelocationFlags::Elf {
                r_type: elf::R_AARCH64_CALL26
            }
        ),
        Target::Aarch64Darwin => matches!(
            reloc.flags(),
            RelocationFlags::MachO {
                r_type: object::macho::ARM64_RELOC_BRANCH26,
                r_pcrel: true,
                r_length: 2,
            }
        ),
        Target::Aarch64Ios | Target::Aarch64IosSim => return Err(bad),
    };
    (valid
        && arch == Aarch64
        && reloc.addend() == 0
        && at.is_multiple_of(4)
        && data
            .get(at as usize..)
            .is_some_and(|s| s.starts_with(&0x9400_0000u32.to_le_bytes())))
    .then_some((at, 4))
    .ok_or(bad)
}

fn owner(
    file: &object::File<'_>,
    target: Target,
    section: &object::Section<'_, '_>,
    site: u64,
    width: u64,
) -> Result<(String, u64), &'static str> {
    let bad = "missing protected caller";
    let address = section.address().checked_add(site).ok_or(bad)?;
    let end = address.checked_add(width).ok_or(bad)?;
    let limit = section.address().checked_add(section.size()).ok_or(bad)?;
    if end > limit {
        return Err(bad);
    }
    let symbols = || {
        file.symbols()
            .filter(|s| {
                s.kind() == object::SymbolKind::Text && s.section_index() == Some(section.index())
            })
            .filter_map(|s| {
                let name = s.name().ok()?.strip_prefix(target.symbol_prefix())?;
                if target.apple().is_some() && s.is_local() && name.starts_with("hirsel.fde.") {
                    return None;
                }
                Some((name, s.address(), s.size()))
            })
    };
    // Mach-O text symbols have no size. Ignore assembler labels without the ABI prefix.
    let mut last = None;
    if target.apple().is_some() {
        for (_, start, _) in symbols() {
            if start <= address {
                last = Some(last.unwrap_or(0).max(start));
            } else if start < end {
                return Err(bad);
            }
        }
    }
    let mut owners = symbols().filter(|&(_, start, size)| match last {
        Some(nearest) => start == nearest,
        None => start <= address && end - start <= size,
    });
    let (caller, start, _) = owners.next().ok_or(bad)?;
    if owners.next().is_some() || caller.is_empty() || start < section.address() {
        return Err("ambiguous protected caller");
    }
    Ok((caller.to_owned(), address - start))
}

pub(super) fn emit(
    object: &mut emitted::write::Object<'_>,
    sites: &Sites,
    target: Target,
    selected: &BTreeMap<String, &[u8]>,
) -> Result<(), String> {
    use emitted::{RelocationFlags as Flags, elf, macho};
    use emitted::{
        SymbolFlags, SymbolKind, SymbolScope,
        write::{Relocation, Symbol, SymbolSection},
    };
    let names = sites.values().cloned().collect::<BTreeSet<_>>();
    embed_selected(object, &names, target, selected)?;
    if names.is_empty() {
        return Ok(());
    }
    let section = match target.object_format() {
        hirsel_core_layout::ObjectFormat::Elf => object.add_section(
            vec![],
            b".text.hirsel.protected".to_vec(),
            emitted::SectionKind::Text,
        ),
        hirsel_core_layout::ObjectFormat::MachO => {
            object.section_id(emitted::write::StandardSection::Text)
        }
    };
    let elf_reloc = |r_type| Flags::Elf { r_type };
    let pc = elf_reloc(elf::R_X86_64_PC32);
    let apple = |r_type, r_pcrel| Flags::MachO {
        r_type,
        r_pcrel,
        r_length: 2,
    };
    // AAPCS64 returns indirectly in x8. Leave x0 and all stack arguments in place.
    let arm = [0x01, 0, 0, 0x90, 0x21, 0, 0, 0x91, 0, 0, 0, 0x14];
    let (code, row_flags, tail, addend) = match target {
        Target::X86_64Linux => (
            [0x48, 0x8d, 0x15, 0, 0, 0, 0, 0xe9, 0, 0, 0, 0],
            &[(3, pc)][..],
            pc,
            -4,
        ),
        Target::Aarch64Linux => (
            arm,
            &[
                (0, elf_reloc(elf::R_AARCH64_ADR_PREL_PG_HI21)),
                (4, elf_reloc(elf::R_AARCH64_ADD_ABS_LO12_NC)),
            ][..],
            elf_reloc(elf::R_AARCH64_JUMP26),
            0,
        ),
        Target::Aarch64Darwin => (
            arm,
            &[
                (0, apple(macho::ARM64_RELOC_PAGE21, true)),
                (4, apple(macho::ARM64_RELOC_PAGEOFF12, false)),
            ][..],
            apple(macho::ARM64_RELOC_BRANCH26, true),
            0,
        ),
        Target::Aarch64Ios | Target::Aarch64IosSim => {
            return Err("unsupported protected thunk".into());
        }
    };
    let host = object.symbol_id(HOST.as_bytes()).unwrap_or_else(|| {
        object.add_symbol(Symbol {
            name: HOST.as_bytes().into(),
            value: 0,
            size: 0,
            kind: SymbolKind::Text,
            scope: SymbolScope::Linkage,
            weak: false,
            section: SymbolSection::Undefined,
            flags: SymbolFlags::None,
        })
    });
    for name in &names {
        let row = object
            .symbol_id(name.as_bytes())
            .ok_or("missing protected row definition")?;
        let id = name
            .strip_prefix(ROW_PREFIX)
            .ok_or("invalid protected row name")?;
        let value = object.append_section_data(section, &code, 16);
        object.add_symbol(Symbol {
            name: format!("{CALL_PREFIX}{id}").into_bytes(),
            value,
            size: code.len() as u64,
            kind: SymbolKind::Text,
            scope: SymbolScope::Linkage,
            weak: false,
            section: SymbolSection::Section(section),
            flags: SymbolFlags::None,
        });
        for (offset, symbol, flags) in row_flags
            .iter()
            .map(|&(offset, flags)| (offset, row, flags))
            .chain([(8, host, tail)])
        {
            object
                .add_relocation(
                    section,
                    Relocation {
                        offset: value + offset,
                        symbol,
                        addend,
                        flags,
                    },
                )
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Mapping {
    target: [String; 4],
    sites: Sites,
    addresses: BTreeMap<String, u64>,
}

impl Mapping {
    pub(in crate::native) fn new(
        options: &NativeOptions,
        sites: Sites,
    ) -> Result<Option<Self>, NativeStop> {
        if sites.is_empty() {
            return Ok(None);
        }
        let target = Target::from_triple(&options.target)
            .ok_or_else(|| NativeStop::Link("missing protected target".into()))?;
        Ok(Some(Self {
            target: tuple(options.backend, target, options.codegen).map(String::from),
            sites,
            addresses: BTreeMap::new(),
        }))
    }

    pub(in crate::native) fn matches_inputs(cached: Option<&Self>, inputs: Option<&Self>) -> bool {
        fn key(m: &Mapping) -> (&[String; 4], &Sites) {
            (&m.target, &m.sites)
        }
        cached.map(key) == inputs.map(key)
    }

    pub(in crate::native) fn resolve(&mut self, image: &[u8]) -> Result<(), String> {
        let file = object::File::parse(image).map_err(|e| e.to_string())?;
        let target = Target::from_triple(&self.target[1]).ok_or("missing protected target")?;
        let mut needed = self
            .sites
            .keys()
            .map(|(name, _)| name.as_str())
            .collect::<BTreeSet<_>>();
        needed.insert(HOST);
        for symbol in file.symbols() {
            let Some(name) = symbol
                .name()
                .ok()
                .and_then(|s| s.strip_prefix(target.symbol_prefix()))
            else {
                continue;
            };
            if needed.contains(name)
                && (symbol.is_undefined()
                    || symbol.kind() != object::SymbolKind::Text
                    || self
                        .addresses
                        .insert(name.into(), symbol.address())
                        .is_some())
            {
                return Err(format!("invalid protected symbol {name}"));
            }
        }
        if let Some(name) = needed
            .into_iter()
            .find(|name| !self.addresses.contains_key(*name))
        {
            return Err(format!("missing protected symbol {name}"));
        }
        Ok(())
    }

    pub(crate) fn verify(&self, image: &[u8]) -> Result<(), String> {
        let target = Target::from_triple(&self.target[1]).ok_or("missing protected target")?;
        if !supported(target) || self.sites.is_empty() {
            return Err("unsupported protected executable".into());
        }
        let evidence = Evidence::parse(AUTHORITY, RECEIPTS)?;
        let selected = units(UNITS, &evidence, self.target.each_ref().map(String::as_str))?;
        self.verify_selected(target, image, &selected)
    }

    fn verify_selected(
        &self,
        target: Target,
        image: &[u8],
        selected: &BTreeMap<String, &[u8]>,
    ) -> Result<(), String> {
        let host = *self.addresses.get(HOST).ok_or("missing protected host")?;
        let mut bindings = BTreeMap::new();
        let mut visited = BTreeSet::new();
        for ((caller, offset), name) in &self.sites {
            let site = self
                .addresses
                .get(caller)
                .and_then(|base| base.checked_add(*offset))
                .ok_or("missing protected caller")?;
            if !visited.insert(site) {
                return Err("duplicate protected call site".into());
            }
            let unit = *selected.get(name).ok_or("missing protected evidence")?;
            protected::verify_call_for(target, image, site, host, unit)?;
            bindings.insert(name, unit);
        }
        protected::verify_set(target, image, &bindings.into_values().collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests;
