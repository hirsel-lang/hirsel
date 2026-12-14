use super::*;

/// Cut the object, detach its debug rows and put its private definitions and
/// references under its module's namespace. A named part defines only its
/// own symbol, when its record marks it strong, and its debug symbol. `alias`
/// keys the part's ELF debug alias: content the libLLVM file never enters,
/// unlike the cache key the part's object is stored under.
pub(super) fn finish(
    alias: ContentHash,
    part: &Part,
    object: &[u8],
    module: &StdModule,
    private_names: &BTreeSet<&[u8]>,
    shared_names: &BTreeSet<&[u8]>,
) -> Result<(NativeObject, Adjacency), String> {
    let (exports, lends) = (&module.exports, module.lends);
    let mut cut =
        hirsel_llvm_lazy::core::split_native_object(object, &[(&part.name, alias)], true, None)?;
    let mut object = cut.pop().ok_or("a release std part cuts to no object")?;
    let strong = hirsel_llvm_lazy::core::strong_definitions(&object.bytes)?;
    let own: BTreeSet<Vec<u8>> = strong
        .into_iter()
        .filter(|name| !std::str::from_utf8(name).is_ok_and(|name| exports.contains(name)))
        .collect();
    if !part.name.is_empty() {
        // Rows name `debug_symbol` on ELF, the function itself on Mach-O.
        let rows = object.debug.iter().flat_map(|d| &d.sections);
        let named = (part.strong && !exports.contains(&part.name)).then_some(&part.name);
        let names = rows.map(|s| &s.symbol).filter(|&s| *s != part.name);
        let expected: BTreeSet<_> = names.chain(named).map(|s| s.as_bytes().to_vec()).collect();
        if own != expected {
            return Err(format!(
                "release std part {} defines other strong symbols than its record names",
                part.name
            ));
        }
    }
    let suffix = |name: &[u8]| {
        symbol_suffix(
            name,
            &module.namespace,
            lends,
            !lends && shared_names.contains(name),
            private_names.contains(name) || own.contains(name),
        )
    };
    let rename = |name: &[u8]| {
        suffix(name).map(|suffix| {
            let mut renamed = name.to_vec();
            renamed.extend_from_slice(suffix.as_bytes());
            renamed
        })
    };
    object.bytes = hirsel_llvm_lazy::core::rewrite_std_symbols(&object.bytes, &rename)?;
    if let Some(debug) = &mut object.debug {
        for section in &mut debug.sections {
            if let Some(suffix) = suffix(section.symbol.as_bytes()) {
                section.symbol.push_str(suffix);
            }
        }
    }
    let names = hirsel_llvm_lazy::core::native_names(&object.bytes)?;
    let adjacency = Adjacency {
        defined: names.defined,
        referenced: names.referenced,
    };
    Ok((object, adjacency))
}
