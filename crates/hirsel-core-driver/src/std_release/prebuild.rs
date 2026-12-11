//! A std side's code: each module joined and specialised once, then lowered,
//! optimised and, for a prebuilt side, generated for every variant.
use super::*;

/// How many modules [`PrebuiltStd::lower`] generates before it puts and
/// commits them: a constant, so the store's packs do not depend on the width.
const MODULE_RUN: usize = 32;

impl PrebuiltStd {
    /// Lower the side for each variant a release build takes, generate every
    /// part's object, and publish them. Each module is specialised once, then
    /// lowered, optimised and generated for every variant on one of
    /// [`std_module_workers`] workers, [`MODULE_RUN`] modules at a time. The
    /// calling thread puts each run's parts and commits them in module order
    /// before the next run, so the store's packs are the same at every width.
    ///
    /// [`std_module_workers`]: crate::native::release::std_module_workers
    pub fn lower(self, consumer_llvm: Option<&Path>) -> Result<(), NativeStop> {
        let llvm = crate::tool_inputs::release_std_llvm(consumer_llvm)?;
        use hirsel_core_ids::CodegenProfile::{Size, Speed};
        let variants: &[_] = if self.units.dependencies.is_some() {
            &[(Speed, true)]
        } else {
            &[(Speed, false), (Size, false), (Speed, true)]
        };
        let generators = variants.iter().map(|&(codegen, pack)| Generator {
            codegen,
            compiler: self.compiler,
            target: &self.target,
            observe_charge: false,
            recording: false,
            track_pack_owners: pack,
            pack_module: pack,
            capture: false,
        });
        let SideUnits {
            roots: requested,
            units,
            files,
            dependencies,
        } = self.units;
        let owners = units
            .iter()
            .map(|(identity, unit)| Ok((identity.clone(), unit.owner()?)))
            .collect::<io::Result<Vec<_>>>()?;
        let named: Vec<_> = files.iter().map(|row| (&*row.path, row.digest)).collect();
        let store = &self.store;
        // The variants the store does not hold yet; a prebuilt side is taken whole.
        let mut generating = Vec::new();
        let mut records = Vec::new();
        for generator in generators {
            let kin = generator.kin(llvm)?;
            let key = side_key(
                kin,
                true,
                &requested,
                &owners,
                &named,
                dependencies.as_deref(),
            )?;
            if let Some(record) = load_record(store, key, kin)?
                && whole(store, key, &record)?
            {
                store.put_keyed(prebuilt_name(kin)?, &encode(&key)?)?;
                continue;
            }
            generating.push(generator);
            records.push((
                kin,
                key,
                StdRecord::new(
                    true,
                    requested.clone(),
                    owners.clone(),
                    dependencies.clone(),
                ),
            ));
        }
        drop(named);
        if !generating.is_empty() {
            let target =
                hirsel_core_layout::Target::from_triple(&self.target).ok_or_else(|| {
                    NativeStop::Entry(format!("`target` names no target {}", self.target))
                })?;
            let total = self.modules.len();
            let mut modules = self.modules.into_iter().enumerate().peekable();
            // A run of modules at a time: the calling thread puts and commits
            // each run before the next starts, so the heap holds one run's
            // objects, and each run's width reads the memory then left. The
            // run is a constant, so the puts and commits keep module order.
            while modules.peek().is_some() {
                let run: Vec<_> = modules.by_ref().take(MODULE_RUN).collect();
                let width = crate::native::release::std_module_workers();
                let _context = hirsel_guard::process_memory_context(format_args!(
                    "prebuilding release code for {total} modules on {width} workers",
                ));
                let built = hirsel_guard::in_order_on(
                    hirsel_guard::Pool {
                        threads: width,
                        stack: hirsel_guard::JOB_STACK,
                    },
                    run,
                    |(index, module)| {
                        let reached = module
                            .reached
                            .into_iter()
                            .map(|identity| {
                                let unit = units[&identity].clone();
                                (identity, unit)
                            })
                            .collect();
                        let prepared = prepare(module.roots, reached, &files, store, false, false)?;
                        let lends = dependencies.is_none()
                            || prepared
                                .kept
                                .roots
                                .iter()
                                .all(|root| library(&root.definition));
                        let generated = generating
                            .iter()
                            .map(|generator| {
                                let emitted =
                                    emit_module(generator, &prepared, index, store, lends)?;
                                generate_module(
                                    generator.codegen,
                                    target,
                                    &prepared,
                                    emitted,
                                    store,
                                )
                            })
                            .collect::<Result<Vec<_>, NativeStop>>()?;
                        Ok::<_, NativeStop>((prepared.kept, generated))
                    },
                )?;
                for (kept, generated) in built {
                    for ((_, key, record), generated) in records.iter_mut().zip(generated) {
                        let offset = record.parts.len();
                        for (j, (frame, adjacency)) in generated.objects.iter().enumerate() {
                            stored::put_prebuilt_object(
                                store,
                                part_name(*key, offset + j)?,
                                frame,
                                adjacency,
                            )?;
                        }
                        let lent = store.put_blob(&generated.lent)?;
                        record.keep(&kept, generated.parts, lent)?;
                    }
                    // A product store holds what it has not published on the heap.
                    store.commit()?;
                }
            }
        }
        for (kin, key, mut record) in records {
            record.close();
            store.put_keyed(key, &encode(&record)?)?;
            store.put_keyed(prebuilt_name(kin)?, &encode(&key)?)?;
        }
        Ok(store.commit()?)
    }
}

impl StdRecord {
    fn new(
        prebuilt: bool,
        requested: Vec<Identity>,
        units: Vec<(Identity, ContentHash)>,
        dependencies: Option<Vec<Vec<u32>>>,
    ) -> Self {
        StdRecord {
            schema: STD_SCHEMA,
            prebuilt,
            requested,
            roots: Vec::new(),
            units,
            summaries: Vec::new(),
            points: BTreeMap::new(),
            exports: Vec::new(),
            parts: Vec::new(),
            lent: Vec::new(),
            dependencies,
        }
    }

    /// Add the next module: what every variant keeps of it, its parts and
    /// its lent bodies' frame.
    fn keep(&mut self, kept: &Kept, parts: Vec<StdPart>, lent: Bare) -> Result<(), NativeStop> {
        self.exports.push(kept.exports.iter().cloned().collect());
        self.parts.extend(parts);
        self.roots.extend(kept.roots.iter().cloned());
        self.summaries.extend(
            kept.codes
                .iter()
                .copied()
                .zip(kept.summaries.iter().cloned()),
        );
        crate::source_delta::extend_file_points(&mut self.points, kept.sources.clone())
            .map_err(NativeStop::Entry)?;
        self.lent.push(lent);
        Ok(())
    }

    /// Put the record's rows in the order its key and readers take.
    fn close(&mut self) {
        self.roots.sort();
        self.summaries.sort_by_key(|(code, _)| *code);
        for (_, points) in self.points.values_mut() {
            points.sort_unstable();
            points.dedup();
        }
    }
}

/// Lower a program's side into its pinned cache directory as one module of
/// bitcode parts, whose objects a link generates. A hit lowers no units.
pub(super) fn lower<U: LowerUnit>(
    options: &Generator<'_>,
    kin: ContentHash,
    side: SideUnits<U>,
    cache: &Store,
    remote: Option<std::sync::Arc<Remote>>,
) -> Result<(Store, ContentHash, StdRecord, u64), NativeStop> {
    let SideUnits {
        roots: requested,
        units,
        files,
        dependencies,
    } = side;
    let owners = units
        .iter()
        .map(|(identity, unit)| Ok((identity.clone(), unit.owner()?)))
        .collect::<io::Result<Vec<_>>>()?;
    let named: Vec<_> = files.iter().map(|row| (&*row.path, row.digest)).collect();
    let key = side_key(
        kin,
        false,
        &requested,
        &owners,
        &named,
        dependencies.as_deref(),
    )?;
    let store = cache.side(key);
    if let Some(record) = load_record(&store, key, kin)?
        && whole(&store, key, &record)?
    {
        remote.iter().for_each(|r| r.offer_side(&store, key));
        return Ok((store, key, record, 0));
    }
    let received = remote.as_deref().map(|r| r.std_side(cache, key));
    if let Some(store) = received.transpose()?.flatten()
        && let Some(record) = load_record(&store, key, kin)?
        && whole(&store, key, &record)?
    {
        return Ok((store, key, record, 0));
    }
    let mut record = StdRecord::new(false, requested, owners, dependencies);
    let prepared = prepare(
        record.requested.clone(),
        units,
        &files,
        &store,
        options.recording,
        options.capture,
    )?;
    let emitted = emit_module(options, &prepared, 0, &store, true)?;
    let mut parts = Vec::with_capacity(emitted.parts.len());
    for (i, (part, code)) in emitted.parts.into_iter().enumerate() {
        store.put_keyed_blob(code_name(key, i)?, &code.read()?)?;
        parts.push(part);
    }
    let lent = stored::put_lent(&store, &emitted.lent)?;
    record.keep(&prepared.kept, parts, lent)?;
    record.close();
    store.put_keyed(key, &encode(&record)?)?;
    remote.iter().for_each(|r| r.offer_side(&store, key));
    let lowered = record.units.len() as u64;
    Ok((store, key, record, lowered))
}

/// A module's code before any generator: its roots' bodies specialised,
/// summarised and versioned once for every variant it is lowered for.
struct Prepared {
    module: hirsel_core_ir::Module,
    /// The root failures name.
    first: Identity,
    kept: Kept,
}

/// What a side's record keeps of a module, whatever its variant.
struct Kept {
    roots: Vec<Identity>,
    codes: Vec<ContentHash>,
    summaries: Vec<Summary>,
    exports: Vec<String>,
    sources: hirsel_core_ir::source::SourceMap,
}

/// Join `units` into one module exporting `roots`, and run every pass a
/// program's release image runs before lowering (`emit_release_image`).
/// `recording` and `capture` are the generator's, which every variant of a
/// prebuilt side shares.
fn prepare<U: LowerUnit>(
    roots: Vec<Identity>,
    units: BTreeMap<Identity, U>,
    files: &[SourceRow],
    store: &Store,
    recording: bool,
    capture: bool,
) -> Result<Prepared, NativeStop> {
    let reached: Vec<Identity> = units.keys().cloned().collect();
    let mut prepared = crate::callable_variants::OrderedUnits::new(
        tempfile::tempfile_in(store.root())?,
        units.len(),
    );
    let mut owners = Vec::with_capacity(units.len());
    let mut annexes = Vec::with_capacity(units.len());
    let mut rows = std::collections::HashSet::new();
    for (index, unit) in units.into_values().enumerate() {
        owners.push(unit.owner());
        let (module, annex) = unit.load()?.into_unrelocated(&mut rows);
        prepared.insert(index, module)?;
        annexes.push(annex);
    }
    drop(rows);
    let sources = crate::native::recipe_build::std_sources(&annexes, files)?;
    drop(annexes);
    // Export roots only so the program can optimize the other instances for its arguments.
    let mut owners = owners.into_iter();
    let body_keys = prepared.specialize(
        &reached,
        crate::callable_variants::Roots::All(&roots),
        SIDE_INSTANCE_LIMIT,
        |identity| {
            let owner = owners.next().expect("one owner per std unit")?;
            Ok((
                FuncId(0),
                owner,
                !identity.closures.is_empty() || !identity.dictionaries.is_empty(),
            ))
        },
    )?;
    if body_keys.is_empty() {
        return Err(NativeStop::Entry(
            "the release std module holds no body".into(),
        ));
    }
    let first = roots
        .first()
        .cloned()
        .ok_or_else(|| NativeStop::Entry("the release std has no root".into()))?;
    let (mut module, _) = prepared.join(&first, &reached)?;
    module.law_observation = recording;
    // Each root's function: the row holding its own body.
    let mut functions: BTreeMap<Identity, FuncId> = BTreeMap::new();
    let wanted: BTreeSet<&Identity> = roots.iter().collect();
    for (f, function) in module.functions.iter().enumerate() {
        let id = FuncId(f as u32);
        if function.body.is_none() || module.code_variants.contains_key(&id) {
            continue;
        }
        let identity = module.identity(function.instance);
        if wanted.contains(&identity) {
            functions.entry(identity).or_insert(id);
        }
    }
    drop(wanted);
    let roots: Vec<Identity> = roots
        .into_iter()
        .filter(|unit| functions.contains_key(unit))
        .collect();
    let ids: Vec<FuncId> = roots.iter().map(|root| functions[root]).collect();
    hirsel_core_ir::residue::specialize(&mut module, None);
    let codes: Vec<_> = ids.iter().map(|&f| module.code_identity(f)).collect();
    let summaries = hirsel_core_ir::step_contexts::specialize_library(&mut module, &ids);
    held::descriptors(&mut module);
    let mut exports = Vec::with_capacity(roots.len() * 2);
    for ((root, code), summary) in roots.iter().zip(&codes).zip(&summaries) {
        exports.push(root.symbol());
        if summary.free {
            exports.push(hirsel_core_ir::symbol(
                hirsel_core_ir::step_contexts::free_identity(*code),
            ));
        }
    }
    hirsel_core_ir::residue::version(&mut module);
    // The last pass, as in a program (`emit_release_image`).
    if capture {
        hirsel_core_ir::capture::apply(&mut module).map_err(|message| NativeStop::Emit {
            definition: first.definition.clone(),
            message,
        })?;
    }
    Ok(Prepared {
        module,
        first,
        kept: Kept {
            roots,
            codes,
            summaries,
            exports,
            sources,
        },
    })
}

/// A module's code for one variant: each part's bitcode, and the bodies it
/// lends a program's inliner.
struct Emitted {
    parts: Vec<(StdPart, deferred::Code)>,
    lent: Vec<u8>,
}

/// Lower and optimise the module `prepared` holds under `options`, as module
/// `index` of its side, and stage each part's bitcode.
fn emit_module(
    options: &Generator<'_>,
    prepared: &Prepared,
    index: usize,
    store: &Store,
    lends: bool,
) -> Result<Emitted, NativeStop> {
    let emit = |message: String| NativeStop::Emit {
        definition: prepared.first.definition.clone(),
        message,
    };
    let mut module = prepared.module.clone();
    module.track_pack_owners = options.track_pack_owners;
    module.pack_module = options.pack_module;
    let target =
        hirsel_core_layout::Target::from_triple(options.target).expect("supported native target");
    let facts = hirsel_core_ir::roles::Facts::program(&[&module], &[]);
    let lowered =
        hirsel_llvm_lazy::lower_std(module, &facts[0], target, options.observe_charge, || {
            tempfile::tempfile_in(store.root())
        })
        .map_err(emit)?;
    drop(facts);
    let mut deferred = deferred::Deferred {
        path: store.root(),
        module: index,
        parts: Vec::new(),
        failure: None,
        spool: crate::native::object_product::Spool::new(store),
    };
    let scope = namespace(index);
    // Outlined partitions own their spawn entries and other weak definitions.
    let lend = if lends {
        hirsel_llvm_lazy::Lend::Lend {
            limit: LEND_LIMIT,
            namespace: &scope,
        }
    } else {
        hirsel_llvm_lazy::Lend::Defer
    };
    let program = lowered
        .emit(
            options.codegen,
            &prepared.kept.exports,
            hirsel_guard::jobs() as u32,
            &mut deferred,
            lend,
        )
        .map_err(emit)?;
    if let Some(error) = deferred.failure {
        return Err(error.into());
    }
    if deferred.parts.is_empty() {
        return Err(NativeStop::Entry(
            "the release std module has no part".into(),
        ));
    }
    Ok(Emitted {
        parts: deferred.parts,
        lent: program.lent,
    })
}

/// A prebuilt module's variant as its store keeps it: its parts, each
/// part's object frame and adjacency, and its lent bodies' frame.
struct Generated {
    parts: Vec<StdPart>,
    objects: Vec<(Vec<u8>, Adjacency)>,
    lent: Vec<u8>,
}

/// Generate every part's object of `emitted`, cut and renamed under its
/// module's namespace ([`finish`]).
fn generate_module(
    codegen: hirsel_core_ids::CodegenProfile,
    target: hirsel_core_layout::Target,
    prepared: &Prepared,
    emitted: Emitted,
    store: &Store,
) -> Result<Generated, NativeStop> {
    let emit = |message: String| NativeStop::Emit {
        definition: prepared.first.definition.clone(),
        message,
    };
    let exports: BTreeSet<String> = prepared.kept.exports.iter().cloned().collect();
    let (parts, codes): (Vec<_>, Vec<_>) = emitted.parts.into_iter().unzip();
    let private: BTreeSet<&[u8]> = parts
        .iter()
        .filter(|part| part.strong && !exports.contains(&part.name))
        .map(|part| part.name.as_bytes())
        .collect();
    let mut objects = Vec::with_capacity(parts.len());
    deferred::generate(
        codegen,
        codes.iter(),
        store.root(),
        target,
        &emit,
        |j, object| {
            let (object, adjacency) =
                finish(codes[j].alias, &parts[j], object, &exports, &private).map_err(emit)?;
            objects.push((stored::object_frame(&object)?, adjacency));
            Ok(())
        },
    )?;
    let lent = stored::lent_frame(&emitted.lent)?;
    Ok(Generated {
        parts,
        objects,
        lent,
    })
}
