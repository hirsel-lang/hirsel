use super::*;

pub(super) fn finish_bindings<Text>(
    image: &mut Image<Text>,
    activation: bool,
    binding: Option<Binding>,
) -> Result<(), String> {
    if !activation
        && binding
            .as_ref()
            .is_some_and(|binding| binding.dev.is_some())
    {
        return Err("development constructor requires activation".into());
    }
    if activation {
        let tail = image.data.len();
        let binding = binding.ok_or("an activation has no binding table")?;
        if let Some(descriptor) = binding.class_install.as_ref() {
            append_private_descriptor(image, hirsel_mod::EntryRole::ClassInstall, descriptor)?;
        }
        if let Some(descriptor) = binding.prepare.as_ref() {
            append_private_descriptor(image, hirsel_mod::EntryRole::Prepare, descriptor)?;
        }
        let texts: FxHashMap<ContentHash, u32> = image
            .entries
            .iter()
            .filter(|entry| entry.role == hirsel_mod::EntryRole::LocalCallable)
            .map(|entry| (entry.identity, entry.text))
            .collect();
        let mut rows: Vec<_> = binding
            .candidates
            .into_iter()
            .filter_map(|mut row| {
                row.adapter = *texts.get(&row.identity)?;
                Some(row)
            })
            .collect();
        let accessor = |at: usize| {
            binding.accessors[at]
                .and_then(|identity| texts.get(&identity).copied())
                .ok_or("the binding table lacks an accessor")
        };
        let handoff = if hirsel_mod::has_bindings_getter(image.imports.iter().copied()) {
            let (identity, input, output) =
                binding.handoff.ok_or("serving factory lacks its handoff")?;
            if Some(input) != binding.table_type {
                return Err("serving factory requires another registration type".into());
            }
            let entry = image
                .entries
                .iter()
                .find(|entry| {
                    entry.role == hirsel_mod::EntryRole::LocalCallable && entry.identity == identity
                })
                .ok_or("serving handoff is missing its descriptor")?;
            if let Some(dev) = binding.dev
                && (dev.table != input
                    || dev.output != output
                    || dev.constructor == identity
                    || !image
                        .entries
                        .iter()
                        .any(|row| row.role == hirsel_mod::EntryRole::ServingFactory))
            {
                return Err("development constructor does not match the serving handoff".into());
            }
            Some(hirsel_mod::Handoff {
                dev: binding.dev,
                descriptor: entry.descriptor,
                output,
            })
        } else if binding.dev.is_some() {
            return Err("development constructor requires a serving handoff".into());
        } else {
            None
        };
        let table = hirsel_mod::BindingTable {
            schema: binding.schema,
            handoff,
            fact: accessor(0)?,
            key: accessor(1)?,
            release: accessor(2)?,
            size: binding.table.0,
            align: binding.table.1,
        };
        let table_at = image.data.len();
        image.append_bindings(&mut rows, table)?;
        // At edit density the tail past the cells takes a power of two, the
        // descriptors at its start and the binding table at its end, so a binding
        // table that grows a little moves neither the band's end nor a cell.
        if image.header.density == hirsel_mod::Density::Edit {
            let len = image.data.len() - tail;
            let gap = len.next_power_of_two() - len;
            image
                .data
                .splice(table_at..table_at, std::iter::repeat_n(0, gap));
        }
    }
    Ok(())
}

fn append_private_descriptor<Text>(
    image: &mut Image<Text>,
    role: hirsel_mod::EntryRole,
    pin: &hirsel_mod::PinnedDescriptor,
) -> Result<(), String> {
    let entry = image
        .entries
        .iter_mut()
        .find(|entry| entry.role == role)
        .ok_or("missing private root")?;
    image.data.resize(image.data.len().next_multiple_of(8), 0);
    let at = image.data.len();
    let offset = offset32((at + hirsel_mod::SLOTS) as u64, "class Install descriptor")?;
    let revision = (hirsel_mod::DESCRIPTOR + pin.identity.len()).next_multiple_of(8);
    image.data.extend_from_slice(&0u64.to_le_bytes());
    image
        .data
        .extend_from_slice(&(pin.identity.len() as u64).to_le_bytes());
    image
        .data
        .extend_from_slice(&(revision as u64).to_le_bytes());
    image.data.extend_from_slice(&pin.identity);
    image.data.resize(at + revision, 0);
    image.data.extend_from_slice(&32u64.to_le_bytes());
    image.data.extend_from_slice(&pin.revision.0);
    image.data_fixups.push(Fixup {
        site: offset,
        kind: Kind::Rel64Text,
        bias: 0,
        addend: i64::from(entry.text),
    });
    entry.descriptor = offset;
    Ok(())
}

pub(super) fn local_callables(
    link: &ResolvedLink<'_>,
    designated: &[LocalCallable<'_>],
    image: &mut Image<impl Sized>,
) -> Result<(), String> {
    let mut by_descriptor: FxHashMap<&[u8], ContentHash> = FxHashMap::default();
    let mut callables: Vec<(ContentHash, &[u8])> = Vec::with_capacity(designated.len());
    for callable in designated {
        let name = callable.descriptor.as_bytes();
        match by_descriptor.entry(name) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(callable.identity);
                callables.push((callable.identity, name));
            }
            std::collections::hash_map::Entry::Occupied(existing) => {
                if *existing.get() != callable.identity {
                    return refuse(format_args!(
                        "local callable descriptor {} maps to conflicting identities",
                        callable.descriptor
                    ));
                }
            }
        }
    }
    callables.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    let named: FxHashSet<u32> = image.entries.iter().map(|row| row.descriptor).collect();
    let text_targets: FxHashMap<u32, i64> = image
        .data_fixups
        .iter()
        .filter(|fixup| fixup.kind == Kind::Rel64Text)
        .map(|fixup| (fixup.site, fixup.addend))
        .collect();
    let mut seen_identities: FxHashSet<ContentHash> = FxHashSet::default();
    for (identity, descriptor_name) in callables {
        let key = PrehashedName::from_bytes(descriptor_name);
        let Some(&(object, symbol, _)) = link.globals.get(&key) else {
            continue;
        };
        let Target::Place(part, offset) = link.resolve(object, symbol, 0)? else {
            continue;
        };
        let Some(start) = link.at.start_of(part) else {
            continue;
        };
        let descriptor = offset32(start + offset, "local callable descriptor")?;
        if named.contains(&descriptor) {
            continue;
        }
        if !seen_identities.insert(identity) {
            return refuse(format_args!("duplicate local callable identity {identity}"));
        }
        let text = text_targets
            .get(&descriptor)
            .and_then(|&n| u32::try_from(n).ok())
            .ok_or("local callable descriptor lacks a text fixup")?;
        image.entries.push(Entry {
            role: hirsel_mod::EntryRole::LocalCallable,
            identity,
            signature: ContentHash([0; 32]),
            text,
            descriptor,
            waits: false,
        });
    }
    Ok(())
}
#[cfg(test)]
#[test]
fn development_constructor_requires_the_linked_handoff_table_and_output() {
    use hirsel_mod::{DevBinding, EntryRole};
    let hash = |i| ContentHash([i; 32]);
    let dev = DevBinding {
        config: hash(1),
        constructor: hash(2),
        table: hash(3),
        supply: hash(4),
        output: hash(5),
    };
    let link = |dev: DevBinding, role| {
        let binding = Binding {
            table: (8, 8),
            table_type: Some(hash(3)),
            handoff: Some((hash(6), hash(3), hash(5))),
            accessors: [Some(hash(7)); 3],
            dev: Some(dev),
            ..Binding::default()
        };
        let row = |id, role| Entry {
            role,
            identity: hash(id),
            signature: ContentHash::default(),
            descriptor: hirsel_mod::SLOTS as u32 + 32 * u32::from(id),
            text: u32::from(id),
            waits: false,
        };
        let mut image = Image {
            header: super::tests::header(),
            text: vec![0; 8],
            data: vec![0; 256],
            entries: vec![
                row(1, EntryRole::ServingFactory),
                row(2, role),
                row(6, EntryRole::LocalCallable),
                row(7, EntryRole::LocalCallable),
            ],
            imports: vec![hirsel_mod::row("hirsel_core_installed_bindings").unwrap()],
            spans: vec![],
            names: vec![],
            cfi: vec![],
            sites: vec![],
            text_fixups: vec![],
            data_fixups: vec![],
        };
        finish_bindings(&mut image, true, Some(binding))?;
        Ok::<_, String>(image.data)
    };
    for bad in [
        DevBinding {
            table: hash(8),
            ..dev
        },
        DevBinding {
            output: hash(8),
            ..dev
        },
        DevBinding {
            constructor: hash(6),
            ..dev
        },
        DevBinding {
            constructor: hash(8),
            ..dev
        },
    ] {
        assert!(link(bad, EntryRole::LocalCallable).is_err());
    }
    assert!(link(dev, EntryRole::Callable).is_err());
    let data = link(dev, EntryRole::LocalCallable).unwrap();
    assert_eq!(&data[data.len() - 8..data.len() - 4], &2u32.to_le_bytes());
    assert_eq!(
        &data[data.len() - 68..data.len() - 64],
        &(hirsel_mod::SLOTS as u32 + 64).to_le_bytes()
    );
}
