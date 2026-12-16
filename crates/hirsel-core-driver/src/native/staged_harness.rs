use super::*;

pub(super) type Test = (Identity, EntryAbi, Option<String>, Option<Module>);

impl StagedObjectBuild {
    /// Share this build's image with `reuses` later builds of the same link
    /// in the request.
    pub fn reuse_link(&mut self, reuse: Arc<LinkReuse>, reuses: usize) {
        self.reuse = Some((reuse, reuses));
    }

    pub fn build(self) -> Result<BuildProduct, NativeStop> {
        self.build_with_options().map(|(built, _)| built)
    }

    pub fn options(&self) -> &NativeOptions {
        &self.options
    }

    pub fn build_with_options(self) -> Result<(BuildProduct, NativeOptions), NativeStop> {
        self.build_test_harness(Vec::new())
    }

    pub fn build_test_harness(
        mut self,
        others: Vec<Self>,
    ) -> Result<(BuildProduct, NativeOptions), NativeStop> {
        let mut tests = Vec::new();
        if !others.is_empty() {
            let mut digests = vec![self.sources_digest];
            for mut other in others {
                if !Arc::ptr_eq(&self.shared.0, &other.shared.0)
                    || self.options.backend != other.options.backend
                    || self.entry.0.package != other.entry.0.package
                    || encode(&crate::native_entry::policy(&self.options))?
                        != encode(&crate::native_entry::policy(&other.options))?
                {
                    return Err(NativeStop::Entry("incompatible native test builds".into()));
                }
                self.rows.append(&mut other.rows);
                self.sources.files.append(&mut other.sources.files);
                self.sources.items.append(&mut other.sources.items);
                self.sources.points.append(&mut other.sources.points);
                self.revisions.append(&mut other.revisions);
                digests.push(other.sources_digest);
                let mut cleanup = None;
                if let (Some((rows, _)), Some((mut more, symbol))) =
                    (&mut self.preemitted, other.preemitted)
                {
                    rows.append(&mut more);
                    cleanup = symbol;
                }
                tests.push((
                    Identity::plain(other.entry),
                    other.entry_abi,
                    cleanup,
                    other.entry_cleanup,
                ));
            }
            let unique = |rows: &mut Vec<u32>| {
                let mut seen = FxHashSet::default();
                rows.retain(|row| seen.insert(*row));
            };
            for rows in [
                &mut self.rows,
                &mut self.sources.files,
                &mut self.sources.items,
                &mut self.sources.points,
                &mut self.revisions,
            ] {
                unique(rows);
            }
            if let Some((rows, _)) = &mut self.preemitted {
                unique(rows);
            }
            self.sources_digest = key("hirsel.test-harness-sources.v1", &digests)?;
            // A single-entry reach record must never name a selector-based image.
            self.staged_reach = None;
        }
        self.assemble(tests)
    }

    pub(super) fn adapters(
        &self,
        tests: Vec<Test>,
        store: &Store,
        objects: &mut Vec<ObjectProduct>,
        compiled_any: &mut bool,
    ) -> Result<Vec<(Identity, EntryAbi, Option<String>)>, NativeStop> {
        let mut adapters = Vec::with_capacity(tests.len());
        for (identity, abi, mut cleanup, module) in tests {
            if let Some(module) = module {
                let env = environment(&self.options, self.inputs.toolchain.runtime)?;
                let object =
                    emit_v4_cleanup(&identity.definition, &module, store, &env, &self.options)?;
                *compiled_any |= object.compiled;
                cleanup = Some(object.instance.symbol());
                objects.push(object);
            }
            adapters.push((identity, abi, cleanup));
        }
        Ok(adapters)
    }
}

impl SharedRows {
    pub(super) fn link_inputs(&mut self, mut inputs: NativeInputs) -> NativeInputs {
        // The walk is complete. Retaining its record reader and a separate
        // library pin per entry exhausts file descriptors before linking.
        inputs.records = None;
        if let Some(lib) = &mut inputs.library {
            if let Some(held) = self.stores.iter().find(|store| store.same_entries(lib)) {
                *lib = held.clone();
            } else {
                self.stores.push(lib.clone());
            }
        }
        inputs
    }
}
