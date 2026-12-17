use super::*;
use crate::program_exports::{ProgramExport, ProgramExportRole};
use crate::reachability::{ReachRecords, Reachable};
use hirsel_core_ir::Identity;

/// A build's reachable set with the native inputs its walk read.
pub struct ReachedObjects<'a> {
    pub reached: Reachable<'a>,
    pub native: NativeInputs,
}
impl<'a> std::ops::Deref for ReachedObjects<'a> {
    type Target = Reachable<'a>;
    fn deref(&self) -> &Reachable<'a> {
        &self.reached
    }
}
impl std::ops::DerefMut for ReachedObjects<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.reached
    }
}
pub(crate) trait ReachedReach {
    fn require_native(
        &self,
        product: &CheckProduct,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> Result<&[Identity], NativeStop>;
}

impl ReachedReach for Reachable<'_> {
    fn require_native(
        &self,
        product: &CheckProduct,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> Result<&[Identity], NativeStop> {
        let instances = self.require()?;
        if options.recording
            && let Some(stop) = self.recording_stop(product, entry)?
        {
            return Err(stop);
        }
        Ok(instances)
    }
}
pub trait ReachedProduct {
    fn reachable_recipe(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> io::Result<Reachable<'_>>;

    /// The build's reachable set for `options`. A Cranelift development build
    /// reads its reach record: if every row it holds is live, the walk's result
    /// is the record's; otherwise unchanged instances expand from its table and
    /// the rest walk their instance records. Modules keep bodies for callable descriptors.
    fn reachable_objects(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> io::Result<ReachedObjects<'_>>;

    /// [`Self::reachable_objects`], rebuilding the instances in `damaged`.
    /// Plans, modules, and development object builds (Cranelift and LLVM)
    /// decode compact bodies per instance.
    fn reachable_rebuilding(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
        damaged: &BTreeSet<Identity>,
        _compact: bool,
    ) -> io::Result<ReachedObjects<'_>>;
}

type ExportVisitor<'a> = dyn FnMut(
        &str,
        &ProgramExport,
        &Reachable<'_>,
        Option<crate::reachability::AdapterReach>,
    ) -> Result<(), NativeStop>
    + 'a;

pub(crate) trait ReachedSteps {
    fn walk_program_exports(
        &self,
        entry: &DefPath,
        reached: &Reachable<'_>,
        options: &NativeOptions,
        visit: Option<&mut ExportVisitor<'_>>,
    ) -> Result<(), NativeStop>;
}

impl ReachedProduct for CheckProduct {
    fn reachable_recipe(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> io::Result<Reachable<'_>> {
        let _phase = crate::meter::trace::span("reach/keys");
        let (limit, target, td) = (
            options.instances(),
            build_target(options)?,
            options.store_teardown,
        );
        if !crate::working_sets::retaining() {
            return hirsel_core_ids::published::catch_io(|| {
                self.reachable_inner(entry, limit, None, None, Some(target), td)
            });
        }
        let key = hirsel_core_ids::encoding::key(
            "hirsel.recipe-reach.v1",
            &(
                self.environment,
                self.image.as_ref().map(|i| i.identity),
                entry,
                limit.count,
                target.triple(),
                td,
            ),
        )?;
        let record = crate::working_sets::RECIPE_REACH
            .get_or(Some(key), || Ok::<_, io::Error>(Arc::default()))?;
        self.reachable_recipe_record(entry, limit, &mut record.lock().unwrap(), Some(target), td)
    }

    fn reachable_objects(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
    ) -> io::Result<ReachedObjects<'_>> {
        self.reachable_rebuilding(entry, options, &BTreeSet::new(), false)
    }

    fn reachable_rebuilding(
        &self,
        entry: &DefPath,
        options: &NativeOptions,
        damaged: &BTreeSet<Identity>,
        _compact: bool,
    ) -> io::Result<ReachedObjects<'_>> {
        let _phase = crate::meter::trace::span("reach");
        let inputs = super::native_inputs(self, options)?;
        let target = Some(build_target(options)?);
        let (lim, td) = (options.instances(), options.store_teardown);
        let mut reached = hirsel_core_ids::published::catch_io(|| {
            let Some(records) = inputs.records.as_ref() else {
                return self.reachable_inner(entry, lim, None, None, target, td);
            };
            // The request and library side share the same writable pack
            // directory. Both instance and cleanup misses are rebuildable.
            records.store.begin_derived_reads()?;
            let walk = ReachRecords {
                records,
                expand: crate::instances::Expand {
                    prior: None,
                    changed: &[],
                    damaged,
                },
                constants: None,
                materialize_hits: options.output_kind == OutputKind::Module,
            };
            // A reach table omits the IR that designates a module's local callables.
            let selection = if walk.materialize_hits {
                None
            } else {
                selection(self, records, entry, options)?
            };
            let Some(selection) = selection else {
                return self.reachable_inner(entry, lim, Some(walk), None, target, td);
            };
            let loaded = crate::reach::load(&records.store, selection)?;
            let record_bytes = loaded.as_ref().map_or(0, |(_, n)| *n);
            let prior = loaded.map(|(r, _)| r);
            let clean = self.diagnostics.is_empty()
                && self.incomplete.is_empty()
                && self.resources.is_empty();
            let constants = self.own_constants()?;
            let live = crate::reach::WalkRows::new(self, target);
            let changed = prior.as_ref().map(|p| p.changed(&live)).unwrap_or_default();
            let entry_live = prior
                .as_ref()
                .is_some_and(|p| p.row(entry).is_some_and(|i| !changed[i]));
            let hit = prior.as_ref().is_some_and(|prior| {
                clean
                    && damaged.is_empty()
                    && prior.constants() == constants
                    && !changed.contains(&true)
                    // A contained module's import table needs its targets'
                    // bodies, which a held record does not keep (FFI-16).
                    && !prior.foreign().any(|function| {
                        self.foreign_capture(function)
                            .is_ok_and(|(_, capture)| capture.imports().is_some_and(|m| !m.is_empty()))
                    })
            });
            if let (true, Some(held)) = (hit, &prior) {
                let (bodies, declarations) = held.counts();
                let instances = (0..held.len())
                    .map(|i| held.entry(i).identity.clone())
                    .collect();
                let mut materialized = crate::instances::InstanceSet::default();
                materialized
                    .foreign
                    .extend(held.foreign().cloned().map(Identity::plain));
                self.bind_foreign_addresses(&mut materialized, lim)?;
                return Ok(Reachable {
                    bodies,
                    declarations,
                    diagnostics: vec![],
                    incomplete: vec![],
                    resources: vec![],
                    first_stops: vec![],
                    leading: None,
                    instances: Ok(instances),
                    counters: crate::reach::ReachCounters {
                        expanded: held.len() as u64,
                        record_bytes: record_bytes as u64,
                        vector: held.rows() as u64,
                        ..Default::default()
                    },
                    materialized,
                    graph: None,
                    reach: Some(crate::reach::Use {
                        selection,
                        prior: Some(prior.expect("a hit holds its record")),
                        hit: true,
                        entry_live,
                        constants,
                        // A hit keeps the record's sections; its build
                        // writes them under a new head when the head moved.
                        draft: None,
                    }),
                });
            }
            let prior_rec = Some(ReachRecords {
                expand: crate::instances::Expand {
                    prior: prior.as_ref(),
                    changed: &changed,
                    damaged,
                },
                constants: Some(&constants),
                ..walk
            });
            let mut reached = self.reachable_inner(entry, lim, prior_rec, None, target, td)?;
            reached.counters.record_bytes = record_bytes as u64;
            let complete = reached.accepted() && reached.first_stops.is_empty();
            let draft = match (complete, reached.graph.take()) {
                (false, _) => None,
                (true, Some(graph)) => {
                    let mut rows = crate::reach::WalkRows::new(self, target);
                    // The walk's rows, recorded again over the nodes it reached.
                    for (path, _) in graph.keys() {
                        rows.header(path);
                    }
                    let draft = crate::reach::Draft::walked(rows.rows, &graph);
                    reached.graph = Some(graph);
                    Some(draft)
                }
                (true, None) => Some(crate::reach::patched(
                    &live,
                    prior.as_ref().unwrap(),
                    &changed,
                )),
            };
            reached.counters.vector = draft.as_ref().map_or(0, |d| d.len(prior.as_ref())) as u64;
            reached.reach = Some(crate::reach::Use {
                selection,
                prior,
                hit: false,
                entry_live,
                constants,
                draft,
            });
            Ok(reached)
        })?;
        Ok(ReachedObjects {
            reached,
            native: inputs,
        })
    }
}

impl ReachedSteps for CheckProduct {
    fn walk_program_exports(
        &self,
        entry: &DefPath,
        reached: &Reachable<'_>,
        options: &NativeOptions,
        mut visit: Option<&mut ExportVisitor<'_>>,
    ) -> Result<(), NativeStop> {
        let instances = reached.require()?;
        let selected_entry = self
            .native_entry
            .as_ref()
            .is_some_and(|(path, _)| path == entry);
        if !options.child_calls.is_empty() && !(selected_entry && self.serving_selection.is_some())
        {
            return Err(NativeStop::Entry(
                "ChildCall requires a serving Place".into(),
            ));
        }
        if !selected_entry {
            return Ok(());
        }
        let Some(exports) = &self.program_exports else {
            if instances.iter().any(|identity| {
                let definition = &identity.definition.0;
                definition.is_toolchain_registration(
                    self.index.supplied_by_toolchain(&definition.package),
                )
            }) {
                return Err(NativeStop::Entry(
                    "a Place must use a hirsel.hcfg package manifest".into(),
                ));
            }
            return Ok(());
        };
        let may_replay = exports
            .values()
            .any(|export| export.role == ProgramExportRole::Replay)
            && self.reaches_place(instances.iter());
        let mut foreign = reached.foreign_functions().next().is_some();
        let mut replay = false;
        for (name, export) in exports {
            if &export.path == entry {
                return Err(NativeStop::Entry(
                    "program.exports: the selected entry has role Serve".into(),
                ));
            }
            if export.role == ProgramExportRole::Replay {
                if !may_replay {
                    continue;
                }
                replay = true;
            }
            let (reach, adapter) = if visit.is_some() && export.role == ProgramExportRole::Replay {
                let identity = Identity::plain(export.path.clone());
                let adapter = hirsel_code_admission::placement::replay_adapter_identity(&identity);
                let slot = if crate::working_sets::retaining() && !options.store_teardown {
                    let key = hirsel_core_ids::encoding::key(
                        "hirsel.replay-walk.v1",
                        &(
                            self.environment,
                            self.image.as_ref().map(|i| i.identity),
                            &adapter,
                            options.instance_limit,
                            &options.target,
                        ),
                    )?;
                    Some(
                        crate::working_sets::REPLAY_WALKS
                            .get_or(Some(key), || Ok::<_, io::Error>(Arc::default()))?,
                    )
                } else {
                    None
                };
                let (reach, adapter) = self.reachable_with_adapter(
                    &export.path,
                    adapter,
                    options.instances(),
                    build_target(options)?,
                    options.store_teardown,
                    slot.as_ref()
                        .map(|slot| slot.lock().unwrap())
                        .as_deref_mut(),
                )?;
                (reach, Some(adapter))
            } else {
                let reach = self.reachable_recipe(&export.path, options)?;
                reach.require()?;
                (reach, None)
            };
            foreign |= reach.foreign_functions().next().is_some();
            if let Some(visit) = &mut visit {
                visit(name, export, &reach, adapter)?;
            }
        }
        if foreign && replay {
            return Err(NativeStop::Entry(
                "program.exports: a release reaching foreign code cannot declare a Replay export"
                    .into(),
            ));
        }
        Ok(())
    }
}
/// The selection: `hirsel.core-reach.v8` over the environment digest, the
/// image, the entry and its declaration part, whether it is a test, the
/// entry policy and the instance limit.
fn selection(
    product: &CheckProduct,
    records: &crate::instances::Records,
    entry: &DefPath,
    options: &NativeOptions,
) -> io::Result<Option<ContentHash>> {
    let decl = product
        .native_entry
        .as_ref()
        .filter(|(path, _)| path == entry)
        .map(|(_, decl)| (decl, false))
        .or_else(|| product.test_entries.get(entry).map(|decl| (decl, true)));
    let Some((decl, test)) = decl else {
        return Ok(None);
    };
    hirsel_core_ids::encoding::key(
        "hirsel.core-reach.v8",
        &(
            records.digest,
            product.environment,
            product.image.as_ref().map(|i| i.identity),
            entry,
            decl,
            test,
            crate::native_entry::policy(options),
            options.instance_limit,
        ),
    )
    .map(Some)
}

pub(crate) fn build_target(options: &NativeOptions) -> io::Result<hirsel_core_layout::Target> {
    hirsel_core_layout::Target::from_triple(&options.target).ok_or_else(|| {
        io::Error::other(format!(
            "PROG-6: `target` names no target {}",
            options.target
        ))
    })
}

#[test]
fn adapter_walk_shares_only_the_exports_current_rows_and_keeps_its_own_limits() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = crate::Driver::new(hirsel_compiler_id::IDENTITY);
    let path = |name| DefPath::from_full(&format!("app@1/main/{name}")).unwrap();
    let entry = path("plain");
    let adapter = Identity::plain(path("adapted"));
    let target = crate::host::HOST_TARGET;
    let mut graph = None;
    for (step, body) in ["x + 1u64", "x + 1u64", "x + 2u64"].iter().enumerate() {
        let source = format!(
            r#"
fn leaf(x: u64) -> u64 {{ {body} }}
fn plain(x: u64) -> u64 {{ leaf(x) }}
fn side(x: u64) -> u64 {{ x + 3u64 }}
fn adapted(x: u64) -> u64 {{ side(plain(x)) }}
"#
        );
        let product = driver
            .check(
                crate::tests::request(&source, dir.path()),
                &mut crate::Meter::new(false),
            )
            .unwrap();
        let limit = crate::InstanceLimit::fixed(4);
        let (export, offline) = product
            .reachable_with_adapter(
                &entry,
                adapter.clone(),
                limit,
                target,
                false,
                Some(&mut graph),
            )
            .unwrap();
        let cold = product
            .reachable_inner(&adapter.definition, limit, None, None, Some(target), false)
            .unwrap();
        assert_eq!(export.require().unwrap().len(), 2);
        assert_eq!(offline.instances, cold.require().unwrap());
        for id in &offline.instances {
            let actual = offline.materialized.meta(id);
            let fresh = cold.materialized.meta(id);
            assert_eq!(actual.body, fresh.body);
            assert_eq!(actual.signatures.own, fresh.signatures.own);
        }
        if step == 1 {
            assert_eq!(export.materialized.recipe_table.len(), 2);
            assert_eq!(offline.materialized.recipe_table.len(), 4);
            assert!(Arc::ptr_eq(
                export.materialized.recipe_prior.as_ref().unwrap(),
                offline.materialized.recipe_prior.as_ref().unwrap()
            ));
        }
        if step == 2 {
            assert!(
                export
                    .materialized
                    .get_opt(&Identity::plain(path("leaf")))
                    .is_some()
            );
            assert!(matches!(
                product.reachable_with_adapter(
                    &entry,
                    adapter.clone(),
                    crate::InstanceLimit::fixed(2),
                    target,
                    false,
                    Some(&mut graph)
                ),
                Err(NativeStop::Entry(_))
            ));
            assert!(matches!(
                product.reachable_with_adapter(&entry, Identity::plain(path("side")), limit,
                    target, false, None), Err(NativeStop::Entry(message)) if message == "invalid offline Replay closure"));
        }
    }
}
