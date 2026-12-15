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
            &[(Speed, true), (Speed, false)]
        } else {
            &[(Speed, false), (Size, false), (Speed, true)]
        };
        let generators = variants.iter().map(|&(codegen, pack)| Generator {
            codegen,
            compiler: self.compiler,
            target: &self.target,
            observe_charge: false,
            recording: false,
            profiling: false,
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
        let prepared = self.prepared.as_ref().map(|binding| binding.digest);
        let rows = unit_rows(
            &units,
            dependencies.as_deref(),
            &files,
            self.prepared.as_ref().map(|binding| &binding.members),
        )?;
        drop(dependencies);
        let named: Vec<_> = files.iter().map(|row| (&*row.path, row.digest)).collect();
        let store = &self.store;
        let mut generating = Vec::new();
        let mut records = Vec::new();
        let shared_symbols: BTreeSet<String> = self
            .modules
            .iter()
            .flat_map(|module| module.shared.iter().map(Identity::symbol))
            .collect();
        let empty_shared = BTreeSet::new();
        for generator in generators {
            let kin = generator.kin(llvm)?;
            let key = side_key(kin, true, prepared, &requested, &rows, &named)?;
            if let Some(record) = load_record(store, key, kin)?
                && whole(store, &record)?
            {
                store.put_keyed(prebuilt_name(kin, prepared)?, &encode(&key)?)?;
                continue;
            }
            generating.push(generator);
            records.push((
                kin,
                key,
                StdRecord::new(
                    true,
                    prepared,
                    requested.clone(),
                    rows.clone(),
                    shared_symbols.clone(),
                ),
            ));
        }
        drop(named);
        let mut published_shared: Vec<BTreeSet<Vec<u8>>> = vec![BTreeSet::new(); generating.len()];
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
                        let lends = module.lends;
                        let namespace = module_namespace(&module)?;
                        let members = module_members(&rows, &module.reached);
                        let reached = module
                            .reached
                            .into_iter()
                            .map(|identity| {
                                let unit = units[&identity].clone();
                                (identity, unit)
                            })
                            .collect();
                        let prepared = prepare(
                            module.roots,
                            module.shared,
                            reached,
                            &files,
                            store,
                            false,
                            false,
                            lends,
                        )?;
                        let row = StdModule {
                            namespace,
                            exports: prepared.kept.exports.iter().cloned().collect(),
                            lends,
                            lent: Bare::default(),
                            members,
                        };
                        let module_shared = if lends {
                            &empty_shared
                        } else {
                            &shared_symbols
                        };
                        let generated = generating
                            .iter()
                            .map(|generator| {
                                let emitted =
                                    emit_module(generator, &prepared, index, store, &row)?;
                                generate_module(
                                    generator.codegen,
                                    target,
                                    &prepared,
                                    emitted,
                                    store,
                                    &row,
                                    module_shared,
                                )
                            })
                            .collect::<Result<Vec<_>, NativeStop>>()?;
                        Ok::<_, NativeStop>((prepared.kept, row, generated))
                    },
                )?;
                for (kept, row, generated) in built {
                    for (((_, _, record), seen_shared), generated) in
                        records.iter_mut().zip(&mut published_shared).zip(generated)
                    {
                        let module = record.modules.len();
                        let mut kept_parts = Vec::with_capacity(generated.parts.len());
                        for (mut part, (frame, adjacency)) in
                            generated.parts.into_iter().zip(generated.objects)
                        {
                            part.module = module;
                            let final_name = part_final_name(&part, &row, &record.shared);
                            let dedup = !row.lends
                                && (final_name.ends_with(SHARED_NAMESPACE.as_bytes())
                                    || part.name.starts_with("hirsel.llvm.cleanup."));
                            if dedup && !seen_shared.insert(final_name) {
                                continue;
                            }
                            let object = stored::put_prebuilt_object(store, &frame, adjacency)?;
                            kept_parts.push((part, Some(object)));
                        }
                        let lent = store.put_blob(&generated.lent)?;
                        let row = StdModule {
                            lent,
                            ..row.clone()
                        };
                        record.keep(&kept, kept_parts, row)?;
                    }
                    // A product store holds what it has not published on the heap.
                    store.commit()?;
                }
            }
        }
        for (kin, key, mut record) in records {
            record.close(kin, None, &files)?;
            store.put_keyed(key, &encode(&record)?)?;
            store.put_keyed(prebuilt_name(kin, prepared)?, &encode(&key)?)?;
        }
        Ok(store.commit()?)
    }
}

/// Each member's row, in identity order: its admitted owner, the prepared
/// member key its body validated under when the side binds a prepared
/// library, the side's files its sites name, and its callees.
fn unit_rows<U: LowerUnit>(
    units: &BTreeMap<Identity, U>,
    dependencies: Option<&[Vec<u32>]>,
    files: &[SourceRow],
    members: Option<&BTreeMap<ContentHash, ContentHash>>,
) -> Result<Vec<StdUnit>, NativeStop> {
    let file_index: BTreeMap<&str, u32> = (files.iter().enumerate())
        .map(|(i, row)| (&*row.path, i as u32))
        .collect();
    units
        .iter()
        .enumerate()
        .map(|(at, (identity, unit))| {
            let member = match members {
                Some(members) => Some(*members.get(&unit.body()).ok_or_else(|| {
                    NativeStop::Entry(format!(
                        "the prepared library validated no member for {}",
                        identity.definition
                    ))
                })?),
                None => None,
            };
            let files = (unit.files().iter())
                .map(|file| {
                    file_index.get(&**file).copied().ok_or_else(|| {
                        NativeStop::Entry(format!("no source row for a std site's file {file}"))
                    })
                })
                .collect::<Result<_, NativeStop>>()?;
            Ok(StdUnit {
                identity: identity.clone(),
                owner: unit.owner()?,
                member,
                files,
                edges: dependencies.map_or_else(Vec::new, |rows| rows[at].clone()),
            })
        })
        .collect()
}

/// A module's lent bodies' one dependency set: every member its join
/// reached, and every member those call.
fn module_members(rows: &[StdUnit], reached: &BTreeSet<Identity>) -> Vec<u32> {
    let mut seen = vec![false; rows.len()];
    let mut pending: Vec<usize> = (reached.iter())
        .filter_map(|id| rows.binary_search_by(|row| row.identity.cmp(id)).ok())
        .collect();
    while let Some(at) = pending.pop() {
        if !std::mem::replace(&mut seen[at], true) {
            pending.extend(rows[at].edges.iter().map(|&callee| callee as usize));
        }
    }
    (0..rows.len() as u32)
        .filter(|&at| seen[at as usize])
        .collect()
}

impl StdRecord {
    fn new(
        prebuilt: bool,
        prepared: Option<ContentHash>,
        requested: Vec<Identity>,
        units: Vec<StdUnit>,
        shared: BTreeSet<String>,
    ) -> Self {
        StdRecord {
            schema: STD_SCHEMA,
            prebuilt,
            prepared,
            requested,
            roots: Vec::new(),
            units,
            points: BTreeMap::new(),
            modules: Vec::new(),
            parts: Vec::new(),
            shared,
        }
    }

    fn keep(
        &mut self,
        kept: &Kept,
        parts: Vec<(Part, Option<PartObject>)>,
        module: StdModule,
    ) -> Result<(), NativeStop> {
        self.modules.push(module);
        self.parts
            .extend(parts.into_iter().map(|(def, object)| StdPart {
                key: ContentHash::default(),
                def,
                unit: None,
                edges: Vec::new(),
                object,
            }));
        self.roots.extend(
            (kept.roots.iter().zip(&kept.codes).zip(&kept.summaries)).map(
                |((identity, &code), summary)| StdRoot {
                    identity: identity.clone(),
                    code,
                    summary: summary.clone(),
                },
            ),
        );
        crate::source_delta::extend_file_points(&mut self.points, kept.sources.clone())
            .map_err(NativeStop::Entry)
    }

    /// Order the record canonically and give each part its key and edges:
    /// the member it defines or else its module's members, and every part
    /// its object names.
    fn close(
        &mut self,
        kin: ContentHash,
        scope: Option<ContentHash>,
        files: &[SourceRow],
    ) -> Result<(), NativeStop> {
        self.roots.sort_by(|a, b| a.identity.cmp(&b.identity));
        for (_, points) in self.points.values_mut() {
            points.sort_unstable();
            points.dedup();
        }
        if !self
            .points
            .keys()
            .map(String::as_str)
            .eq(files.iter().map(|row| &*row.path))
        {
            return Err(NativeStop::Entry(
                "the release std's points name other files than its members".into(),
            ));
        }
        let mut symbols: BTreeMap<Vec<u8>, u32> = (self.units.iter().enumerate())
            .map(|(at, unit)| (unit.identity.symbol().into_bytes(), at as u32))
            .collect();
        for root in &self.roots {
            if root.summary.free {
                let at = self
                    .units
                    .binary_search_by(|unit| unit.identity.cmp(&root.identity))
                    .expect("a root is a member") as u32;
                let free = hirsel_core_ir::step_contexts::free_identity(root.code);
                symbols.insert(hirsel_core_ir::symbol(free).into_bytes(), at);
            }
        }
        let digests = component_digests(&self.units)?;
        let finals: Vec<Vec<u8>> = (self.parts.iter())
            .map(|part| part_final_name(&part.def, &self.modules[part.def.module], &self.shared))
            .collect();
        let named: BTreeMap<&[u8], u32> = (finals.iter().enumerate())
            .filter(|(p, name)| !name.is_empty() && self.parts[*p].def.strong)
            .map(|(p, name)| (name.as_slice(), p as u32))
            .collect();
        let mut module_digests = vec![None; self.modules.len()];
        let mut keyed = Vec::with_capacity(self.parts.len());
        for (p, part) in self.parts.iter().enumerate() {
            let name = part.def.name.as_bytes();
            let unit = content_symbol(name)
                .and_then(|stem| symbols.get(stem))
                .or_else(|| symbols.get(name))
                .copied();
            // A member's digest covers its whole closure, and a selection
            // reaches a member from every member of that closure, so one
            // edge stands for all of it.
            let (digest, mut edges) = match unit {
                Some(at) => (Some(digests[at as usize]), vec![Edge::Inlined(at)]),
                None if content_named(&part.def.name) => (None, Vec::new()),
                None => {
                    let module = part.def.module;
                    let digest = match module_digests[module] {
                        Some(digest) => digest,
                        None => {
                            let members: Vec<ContentHash> = (self.modules[module].members)
                                .iter()
                                .map(|&at| digests[at as usize])
                                .collect();
                            let digest = hirsel_core_ids::encoding::key(
                                "hirsel.core-std-module.v1",
                                &members,
                            )?;
                            *module_digests[module].insert(digest)
                        }
                    };
                    (Some(digest), vec![Edge::Module])
                }
            };
            for referenced in part.object.iter().flat_map(|o| &o.adjacency.referenced) {
                let Some(&q) = named.get(referenced.as_slice()) else {
                    continue;
                };
                if q as usize == p {
                    continue;
                }
                let target = &self.parts[q as usize].def;
                edges.push(if referenced.ends_with(SHARED_NAMESPACE.as_bytes()) {
                    Edge::Shared(q)
                } else if referenced.as_slice() != target.name.as_bytes() {
                    Edge::Private(q)
                } else {
                    Edge::Imported(q)
                });
            }
            edges.sort_unstable();
            edges.dedup();
            let key = hirsel_core_ids::encoding::key(
                "hirsel.core-std-part.v3",
                &(kin, scope, &finals[p], part.def.strong, digest),
            )?;
            keyed.push((key, unit, edges));
        }
        for (part, (key, unit, edges)) in self.parts.iter_mut().zip(keyed) {
            part.key = key;
            part.unit = unit;
            part.edges = edges;
        }
        Ok(())
    }
}

fn content_named(name: &str) -> bool {
    name.starts_with("hirsel.g.") || name.starts_with("hirsel.llvm.cleanup.")
}

/// Each member's digest over its whole consumed closure: its strongly
/// connected component's sorted rows, with internal edges as ordinals and
/// outgoing edges as their components' digests, and its ordinal there.
fn component_digests(units: &[StdUnit]) -> io::Result<Vec<ContentHash>> {
    let n = units.len();
    let unvisited = u32::MAX;
    let (mut index, mut low) = (vec![unvisited; n], vec![0u32; n]);
    let mut on_stack = vec![false; n];
    let (mut stack, mut components) = (Vec::new(), Vec::<Vec<usize>>::new());
    let mut component = vec![usize::MAX; n];
    let mut next = 0u32;
    for start in 0..n {
        if index[start] != unvisited {
            continue;
        }
        let mut work = vec![(start, 0usize)];
        index[start] = next;
        low[start] = next;
        next += 1;
        stack.push(start);
        on_stack[start] = true;
        while let Some(&(v, i)) = work.last() {
            if let Some(&w) = units[v].edges.get(i) {
                work.last_mut().expect("a frame").1 += 1;
                let w = w as usize;
                if index[w] == unvisited {
                    index[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    work.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
            if low[v] == index[v] {
                let mut members = Vec::new();
                loop {
                    let w = stack.pop().expect("a component member");
                    on_stack[w] = false;
                    component[w] = components.len();
                    members.push(w);
                    if w == v {
                        break;
                    }
                }
                members.sort_unstable();
                components.push(members);
            }
        }
    }
    let mut component_digest = Vec::with_capacity(components.len());
    let mut digests = vec![ContentHash::default(); n];
    for (c, members) in components.iter().enumerate() {
        let rows = members
            .iter()
            .map(|&at| {
                let unit = &units[at];
                let mut internal = Vec::new();
                let mut outgoing = Vec::new();
                for &callee in &unit.edges {
                    let callee = callee as usize;
                    if component[callee] == c {
                        internal
                            .push(members.binary_search(&callee).expect("same component") as u32);
                    } else {
                        outgoing.push(component_digest[component[callee]]);
                    }
                }
                internal.sort_unstable();
                outgoing.sort_unstable();
                outgoing.dedup();
                (&unit.identity, unit.owner, unit.member, internal, outgoing)
            })
            .collect::<Vec<_>>();
        let digest = hirsel_core_ids::encoding::key("hirsel.core-std-component.v1", &rows)?;
        component_digest.push(digest);
        for (ordinal, &at) in members.iter().enumerate() {
            digests[at] = hirsel_core_ids::encoding::key(
                "hirsel.core-std-member.v1",
                &(digest, ordinal as u32),
            )?;
        }
    }
    Ok(digests)
}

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
    let rows = unit_rows(&units, dependencies.as_deref(), &files, None)?;
    let named: Vec<_> = files.iter().map(|row| (&*row.path, row.digest)).collect();
    let key = side_key(kin, false, None, &requested, &rows, &named)?;
    let store = cache.side(key);
    if let Some(record) = load_record(&store, key, kin)?
        && whole(&store, &record)?
    {
        remote.iter().for_each(|r| r.offer_side(&store, key));
        return Ok((store, key, record, 0));
    }
    let received = remote.as_deref().map(|r| r.std_side(cache, key));
    if let Some(store) = received.transpose()?.flatten()
        && let Some(record) = load_record(&store, key, kin)?
        && whole(&store, &record)?
    {
        return Ok((store, key, record, 0));
    }
    let members = (0..rows.len() as u32).collect();
    let mut record = StdRecord::new(false, None, requested, rows, BTreeSet::new());
    let prepared = prepare(
        record.requested.clone(),
        Vec::new(),
        units,
        &files,
        &store,
        options.recording,
        options.capture,
        true,
    )?;
    let module = StdModule {
        namespace: STD_NAMESPACE.to_owned(),
        exports: prepared.kept.exports.iter().cloned().collect(),
        lends: true,
        lent: Bare::default(),
        members,
    };
    let emitted = emit_module(options, &prepared, 0, &store, &module)?;
    let (parts, codes): (Vec<_>, Vec<_>) = emitted.parts.into_iter().unzip();
    let lent = stored::put_lent(&store, &emitted.lent)?;
    record.keep(
        &prepared.kept,
        parts.into_iter().map(|part| (part, None)).collect(),
        StdModule { lent, ..module },
    )?;
    record.close(kin, Some(key), &files)?;
    for (part, code) in record.parts.iter().zip(codes) {
        store.put_keyed_blob(code_name(part.key)?, &code.read()?)?;
    }
    store.put_keyed(key, &encode(&record)?)?;
    remote.iter().for_each(|r| r.offer_side(&store, key));
    let lowered = record.units.len() as u64;
    Ok((store, key, record, lowered))
}

struct Prepared {
    module: hirsel_core_ir::Module,
    first: Identity,
    emit_exports: Vec<String>,
    kept: Kept,
}

struct Kept {
    roots: Vec<Identity>,
    codes: Vec<ContentHash>,
    summaries: Vec<Summary>,
    exports: Vec<String>,
    sources: hirsel_core_ir::source::SourceMap,
}

#[allow(clippy::too_many_arguments)]
fn prepare<U: LowerUnit>(
    roots: Vec<Identity>,
    shared: Vec<Identity>,
    units: BTreeMap<Identity, U>,
    files: &[SourceRow],
    store: &Store,
    recording: bool,
    capture: bool,
    lends: bool,
) -> Result<Prepared, NativeStop> {
    let reached: Vec<Identity> = units.keys().cloned().collect();
    let all_roots: Vec<Identity> = roots.iter().chain(&shared).cloned().collect();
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
        crate::callable_variants::Roots::All(&all_roots),
        crate::InstanceLimit::fixed(SIDE_INSTANCE_LIMIT),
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
    let first = all_roots
        .first()
        .cloned()
        .ok_or_else(|| NativeStop::Entry("the release std has no root".into()))?;
    let (mut module, _) = prepared.join(&first, &reached)?;
    module.law_observation = recording;
    let mut functions: BTreeMap<Identity, FuncId> = BTreeMap::new();
    let wanted: BTreeSet<&Identity> = all_roots.iter().collect();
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
    let shared: Vec<Identity> = shared
        .into_iter()
        .filter(|unit| functions.contains_key(unit))
        .collect();
    let all_ids: Vec<FuncId> = roots
        .iter()
        .chain(&shared)
        .map(|root| functions[root])
        .collect();
    hirsel_core_ir::residue::specialize(&mut module, None);
    let public_count = roots.len();
    let codes: Vec<_> = all_ids[..public_count]
        .iter()
        .map(|&f| module.code_identity(f))
        .collect();
    // Packed library deferred modules (`lends == false`, runner@1/store@1) are
    // only linked into packed Places (`closed_executable == false`), which
    // never specialize step-free entry points. Skipping `specialize_library`
    // avoids duplicating every body into `.checked.body`/`.checked.ok` copies.
    let summaries = if lends {
        let mut summaries =
            hirsel_core_ir::step_contexts::specialize_library(&mut module, &all_ids);
        summaries.truncate(public_count);
        summaries
    } else {
        vec![
            Summary {
                free: false,
                opens_bound: true,
                launches: true,
                calls_values: u64::MAX,
            };
            public_count
        ]
    };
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
    let mut emit_exports = Vec::with_capacity(exports.len() + shared.len());
    emit_exports.extend(exports.iter().cloned());
    emit_exports.extend(shared.iter().map(Identity::symbol));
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
        emit_exports,
        kept: Kept {
            roots,
            codes,
            summaries,
            exports,
            sources,
        },
    })
}

struct Emitted {
    parts: Vec<(Part, deferred::Code)>,
    lent: Vec<u8>,
}

fn emit_module(
    options: &Generator<'_>,
    prepared: &Prepared,
    index: usize,
    store: &Store,
    row: &StdModule,
) -> Result<Emitted, NativeStop> {
    let lends = row.lends;
    let emit = |message: String| NativeStop::Emit {
        definition: prepared.first.definition.clone(),
        message,
    };
    let mut module = prepared.module.clone();
    module.track_pack_owners = options.track_pack_owners;
    module.pack_module = options.pack_module;
    module.profiling = options.profiling;
    let target =
        hirsel_core_layout::Target::from_triple(options.target).expect("supported native target");
    let facts = hirsel_core_ir::roles::Facts::program(&[&module], &[]);
    let lowered = if lends {
        hirsel_llvm_lazy::lower_std(module, &facts[0], target, options.observe_charge, || {
            tempfile::tempfile_in(store.root())
        })
    } else {
        hirsel_llvm_lazy::lower_std_partition(
            module,
            &facts[0],
            target,
            options.observe_charge,
            || tempfile::tempfile_in(store.root()),
        )
    }
    .map_err(emit)?;
    drop(facts);
    let mut deferred = deferred::Deferred {
        path: store.root(),
        module: index,
        parts: Vec::new(),
        failure: None,
        spool: crate::native::object_product::Spool::new(store),
    };
    // Outlined partitions own their spawn entries and other weak definitions.
    let lend = if lends {
        hirsel_llvm_lazy::Lend::Lend {
            limit: LEND_LIMIT,
            namespace: &row.namespace,
        }
    } else {
        hirsel_llvm_lazy::Lend::Defer
    };
    let program = lowered
        .emit(
            options.codegen,
            &prepared.emit_exports,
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

struct Generated {
    parts: Vec<Part>,
    objects: Vec<(Vec<u8>, Adjacency)>,
    lent: Vec<u8>,
}

fn generate_module(
    codegen: hirsel_core_ids::CodegenProfile,
    target: hirsel_core_layout::Target,
    prepared: &Prepared,
    emitted: Emitted,
    store: &Store,
    row: &StdModule,
    shared: &BTreeSet<String>,
) -> Result<Generated, NativeStop> {
    let emit = |message: String| NativeStop::Emit {
        definition: prepared.first.definition.clone(),
        message,
    };
    let exports: BTreeSet<String> = prepared.kept.exports.iter().cloned().collect();
    let (parts, codes): (Vec<_>, Vec<_>) = emitted.parts.into_iter().unzip();
    let shared_bytes: BTreeSet<&[u8]> = shared.iter().map(String::as_bytes).collect();
    let private: BTreeSet<&[u8]> = parts
        .iter()
        .filter(|part| part.strong && !exports.contains(&part.name) && !shared.contains(&part.name))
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
            let (object, adjacency) = finish(
                codes[j].alias,
                &parts[j],
                object,
                row,
                &private,
                &shared_bytes,
            )
            .map_err(emit)?;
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

#[cfg(test)]
mod key_laws {
    use super::*;

    fn id(name: &str) -> Identity {
        Identity::plain(DefPath::core(name))
    }

    /// `a` calls `b`; `c` is unrelated. Each member gets a part named by its
    /// symbol, in the module `place` gives it.
    fn keys(owners: [&str; 3], place: [usize; 3]) -> Vec<ContentHash> {
        let units = ["a", "b", "c"]
            .into_iter()
            .zip(owners)
            .map(|(name, owner)| StdUnit {
                identity: id(name),
                owner: ContentHash::of_bytes(owner.as_bytes()),
                member: None,
                files: Vec::new(),
                edges: if name == "a" { vec![1] } else { Vec::new() },
            })
            .collect();
        let mut record = StdRecord::new(true, None, Vec::new(), units, BTreeSet::new());
        record.modules = (0..3)
            .map(|m| StdModule {
                namespace: format!("$m{m}$std"),
                exports: BTreeSet::new(),
                lends: false,
                lent: Bare::default(),
                members: Vec::new(),
            })
            .collect();
        record.parts = ["a", "b", "c"]
            .into_iter()
            .zip(place)
            .map(|(name, module)| StdPart {
                key: ContentHash::default(),
                def: Part {
                    name: id(name).symbol(),
                    strong: false,
                    module,
                },
                unit: None,
                edges: Vec::new(),
                object: None,
            })
            .collect();
        record
            .close(ContentHash::of_bytes(b"kin"), None, &[])
            .unwrap();
        record.parts.iter().map(|part| part.key).collect()
    }

    #[test]
    fn a_part_key_follows_its_consumed_closure_only() {
        let base = keys(["a", "b", "c"], [0, 1, 2]);
        assert_eq!(keys(["a", "b", "c"], [2, 0, 1]), base, "module order");
        let unrelated = keys(["a", "b", "c changed"], [0, 1, 2]);
        assert_eq!(unrelated[..2], base[..2]);
        assert_ne!(unrelated[2], base[2]);
        let callee = keys(["a", "b changed", "c"], [0, 1, 2]);
        assert_ne!(callee[0], base[0]);
        assert_ne!(callee[1], base[1]);
        assert_eq!(callee[2], base[2]);
    }

    /// The encoded record of a call chain `m0 → … → m(n-1)` in one module,
    /// one part per member and a private part beside them.
    fn chain_record_bytes(n: u32) -> usize {
        let name = |i: u32| format!("m{i:05}");
        let units = (0..n)
            .map(|i| StdUnit {
                identity: id(&name(i)),
                owner: ContentHash::of_bytes(name(i).as_bytes()),
                member: None,
                files: Vec::new(),
                edges: if i + 1 < n { vec![i + 1] } else { Vec::new() },
            })
            .collect();
        let mut record = StdRecord::new(true, None, Vec::new(), units, BTreeSet::new());
        record.modules = vec![StdModule {
            namespace: "$m0$std".into(),
            exports: BTreeSet::new(),
            lends: false,
            lent: Bare::default(),
            members: (0..n).collect(),
        }];
        record.parts = (0..n)
            .map(|i| id(&name(i)).symbol())
            .chain(["private".to_owned()])
            .map(|name| StdPart {
                key: ContentHash::default(),
                def: Part {
                    name,
                    strong: false,
                    module: 0,
                },
                unit: None,
                edges: Vec::new(),
                object: None,
            })
            .collect();
        record
            .close(ContentHash::of_bytes(b"kin"), None, &[])
            .unwrap();
        encode(&record).unwrap().len()
    }

    /// Every member of a chain consumes the rest of it, so a record that
    /// spelled out each part's closure would quadruple when the chain
    /// doubles. A packed library's record has thousands of members.
    #[test]
    fn a_closed_record_grows_linearly_with_a_call_chain() {
        let (small, large) = (chain_record_bytes(1024), chain_record_bytes(2048));
        assert!(
            large * 2 < small * 5,
            "{small} bytes at 1024 members, {large} at 2048"
        );
    }
}
