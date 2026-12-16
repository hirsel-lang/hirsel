//! The objects a program's link takes from its std side.
use super::*;

/// Where a link finds one definition: the record and its part.
type At = (usize, usize);

impl StdSide {
    /// The std's objects a link of `program` takes: each part defining a
    /// symbol `program`'s objects name and do not define, and each part
    /// defining one those parts name, in turn. A record's part defines one
    /// name; two records defining it must agree on its key. The shared cache
    /// holds each lowered part's object, or gets it, generated from the
    /// part's bitcode alone, as its program would have generated it, under
    /// the link contract. An installed part's object is read and checked
    /// against its record.
    pub(in crate::native) fn objects(
        &self,
        program: &[ObjectProduct],
        options: &NativeOptions,
        (scratch, spool): (&Store, &crate::native::object_product::Spool),
    ) -> Result<Vec<ObjectProduct>, NativeStop> {
        self.objects_for(options, (scratch, spool), |emit| {
            let mut named = Vec::new();
            for object in program {
                let bytes = object.link_bytes()?.expect("a verified release object");
                named.extend(
                    hirsel_llvm_lazy::core::undefined_symbols(bytes.as_ref()).map_err(emit)?,
                );
            }
            Ok(named)
        })
    }

    pub(in crate::native) fn objects_for(
        &self,
        options: &NativeOptions,
        (scratch, spool): (&Store, &crate::native::object_product::Spool),
        named: impl FnOnce(&dyn Fn(String) -> NativeStop) -> Result<Vec<Vec<u8>>, NativeStop>,
    ) -> Result<Vec<ObjectProduct>, NativeStop> {
        let Some(instance) = self.parts.iter().find_map(|parts| parts.instance.as_ref()) else {
            return Ok(Vec::new());
        };
        let emit = |message: String| NativeStop::Emit {
            definition: instance.definition.clone(),
            message,
        };
        let mut by_name = BTreeMap::<Vec<u8>, At>::new();
        for (source, parts) in self.parts.iter().enumerate() {
            for (i, part) in parts.parts.iter().enumerate() {
                if part.def.name.is_empty() {
                    continue;
                }
                let name =
                    part_final_name(&part.def, &parts.modules[part.def.module], &parts.shared);
                match by_name.get(&name) {
                    Some(&(other, j)) if self.parts[other].parts[j].key != part.key => {
                        return Err(emit(format!(
                            "installed std records define {} differently",
                            String::from_utf8_lossy(&name)
                        )));
                    }
                    Some(_) => {}
                    None => {
                        by_name.insert(name, (source, i));
                    }
                }
            }
        }
        let mut taken = BTreeSet::<At>::new();
        let mut reach = |names: Vec<Vec<u8>>| -> Result<Vec<At>, NativeStop> {
            let mut next = Vec::new();
            for name in names {
                match by_name.get(&name) {
                    Some(&at) => {
                        if taken.insert(at) {
                            next.push(at);
                        }
                    }
                    None if name.ends_with(STD_NAMESPACE.as_bytes()) => {
                        return Err(emit(format!(
                            "no part of the release std defines {}",
                            String::from_utf8_lossy(&name)
                        )));
                    }
                    None => {}
                }
            }
            Ok(next)
        };
        let mut next = if by_name.is_empty() {
            (self.parts.iter().enumerate())
                .flat_map(|(source, parts)| (0..parts.parts.len()).map(move |i| (source, i)))
                .collect()
        } else {
            reach(named(&emit)?)?
        };
        let product = |store: &Store, key, bare: Bare, object: NativeObject| {
            let frame = spool.put(&object.bytes, bare.check)?;
            io::Result::Ok(ObjectProduct::staged(
                (instance.clone(), key),
                store,
                bare,
                frame,
                object
                    .debug
                    .map(|debug| spool.put_debug(debug))
                    .transpose()?,
                false,
            ))
        };
        let mut linked = BTreeMap::new();
        let mut installed = BTreeMap::<_, Vec<_>>::new();
        while !next.is_empty() {
            let mut named = Vec::new();
            let mut missed = Vec::new();
            for (source, i) in next {
                let parts = &self.parts[source];
                let store = parts
                    .store
                    .as_ref()
                    .expect("a std side with parts has a store");
                let part = &parts.parts[i];
                if let Some(object) = &part.object {
                    named.extend(object.adjacency.referenced.iter().cloned());
                    installed
                        .entry((
                            source,
                            object.frame.address,
                            object.frame.check,
                            object.length,
                        ))
                        .or_default()
                        .push((i, part.key, object));
                    continue;
                }
                if parts.prebuilt {
                    return Err(NativeStop::Entry(
                        "an installed release std part has no object".into(),
                    ));
                }
                match native_object::load_std(store, part.key)? {
                    Some((bare, object, adjacency)) => {
                        named.extend(adjacency.referenced);
                        linked.insert((source, i), product(store, part.key, bare, object)?);
                    }
                    None => missed.push((source, i)),
                }
            }
            if !missed.is_empty() {
                generate_missed(
                    self,
                    &missed,
                    options,
                    scratch,
                    &emit,
                    |at, store, key, (bare, object), adjacency| {
                        named.extend(adjacency.referenced);
                        linked.insert(at, product(store, key, bare, object)?);
                        Ok(())
                    },
                )?;
            }
            next = if by_name.is_empty() {
                Vec::new()
            } else {
                reach(named)?
            };
        }
        // Walk adjacency first. Then inflate each reached block once, staging
        // only selected objects in the same link order as individually stored parts.
        let (mut installed_reads, mut installed_bytes) = (0u64, 0u64);
        for ((source, _, _, length), parts) in installed {
            let store = self.parts[source].store.as_ref().expect("installed store");
            let block = parts[0].2.block(store)?;
            installed_bytes += length;
            for (i, key, object) in parts {
                let (bare, native) = object.read(&block)?;
                linked.insert((source, i), product(store, key, bare, native)?);
                installed_reads += 1;
            }
        }
        let products: Vec<_> = linked.into_values().collect();
        #[cfg(any(test, feature = "native-test-fixtures"))]
        adjacency_laws::selected(&products, installed_reads);
        crate::meter::trace::count(
            crate::meter::trace::INSTALLED_STD_OBJECT_READS,
            installed_reads,
        );
        crate::meter::trace::count("installed std object bytes", installed_bytes);
        if self.uses_prepared_libraries() {
            crate::meter::trace::count("installed packed library object reads", installed_reads);
        }
        Ok(products)
    }

    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn codes(&self) -> Vec<Vec<u8>> {
        let parts = self.parts.first().expect("a std with parts");
        let store = parts.store.as_ref().expect("a std with parts");
        (parts.parts.iter())
            .map(|part| {
                let code = store.get_keyed_blob(code_name(part.key).unwrap());
                code.unwrap().expect("a part's bitcode").1.to_vec()
            })
            .collect()
    }
}

/// Generate each missed lowered part from its bitcode and publish its object
/// under its part key.
fn generate_missed(
    side: &StdSide,
    missed: &[At],
    options: &NativeOptions,
    scratch: &Store,
    emit: &impl Fn(String) -> NativeStop,
    mut each: impl FnMut(
        At,
        &Store,
        ContentHash,
        (Bare, NativeObject),
        Adjacency,
    ) -> Result<(), NativeStop>,
) -> Result<(), NativeStop> {
    let bitcode_spool = crate::native::object_product::Spool::new(scratch);
    let bitcode = missed
        .iter()
        .map(|&(source, i)| {
            let parts = &side.parts[source];
            let store = parts
                .store
                .as_ref()
                .expect("a std side with parts has a store");
            let (_, code) = store
                .get_keyed_blob(code_name(parts.parts[i].key)?)?
                .ok_or_else(|| {
                    NativeStop::Entry("a release std part's bitcode is missing".into())
                })?;
            Ok(deferred::Code::stage(&bitcode_spool, &code)?)
        })
        .collect::<Result<Vec<_>, NativeStop>>()?;
    let target =
        hirsel_core_layout::Target::from_triple(&options.target).expect("supported native target");
    let privates: Vec<_> = (side.parts.iter())
        .map(|parts| private_names(&parts.parts, &parts.modules, &parts.shared))
        .collect();
    let shared: Vec<BTreeSet<&[u8]>> = (side.parts.iter())
        .map(|parts| parts.shared.iter().map(String::as_bytes).collect())
        .collect();
    let empty = BTreeSet::new();
    deferred::generate(
        options.codegen,
        bitcode.iter(),
        scratch.root(),
        target,
        emit,
        |n, object| {
            let (source, i) = missed[n];
            let parts = &side.parts[source];
            let part = &parts.parts[i];
            let module = &parts.modules[part.def.module];
            let module_shared = if module.lends {
                &empty
            } else {
                &shared[source]
            };
            let (object, adjacency) = finish(
                bitcode[n].alias,
                &part.def,
                object,
                module,
                &privates[source][part.def.module],
                module_shared,
            )
            .map_err(emit)?;
            let store = parts
                .store
                .as_ref()
                .expect("a std side with parts has a store");
            let bare = native_object::publish_std(store, part.key, &object, &adjacency)?;
            each((source, i), store, part.key, (bare, object), adjacency)
        },
    )
}
