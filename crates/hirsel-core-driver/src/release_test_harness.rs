use super::*;

pub(super) struct TestRoot {
    pub(super) identity: Identity,
    pub(super) decl: EntryDecl,
    pub(super) recipe: ContentHash,
}

impl Publication {
    /// Join admitted closures only for this process image. No individual recipe
    /// or assembly record describes a multi-entry test executable.
    pub fn assemble_test_harness(
        mut self,
        options: &NativeOptions,
        counters: crate::reach::ReachCounters,
        library: Option<&Path>,
        others: impl Iterator<Item = Result<Self, NativeStop>>,
    ) -> Result<BuildProduct, NativeStop> {
        crate::working_sets::finish_materialisation();
        let store = Store::cas(&options.cas)?;
        if !options.llvm_release() || self.reaches_place() {
            return Err(NativeStop::Entry("expected a release test image".into()));
        }
        let mut tests = Vec::new();
        let mut sources: BTreeSet<_> = self.recipe.sources.drain(..).collect();
        let mut prepared: BTreeSet<_> = self.recipe.prepared.drain(..).collect();
        let mut toolchain: BTreeSet<_> = self.recipe.toolchain.drain(..).collect();
        let mut checked = cursor_publication::checked(&store, options.compiler, self.root)?;
        let main = self.recipe.serve().expect("checked main").identity.clone();
        for other in others {
            let other = other?;
            let identity = other.recipe.serve().expect("checked test").identity.clone();
            let (_, decl) = other.launch(options)?;
            let launch = &other.recipe.launch;
            let base = &self.recipe.launch;
            if main.definition.0.package != identity.definition.0.package
                || launch.grants != base.grants
                || launch.root_limit != base.root_limit
                || launch.target != base.target
                || launch.backend != base.backend
                || launch.accepts_place_links
                || base.accepts_place_links
                || !other.recipe.foreign_modules.is_empty()
                || !self.recipe.foreign_modules.is_empty()
                || other.reaches_place()
            {
                return Err(NativeStop::Entry(
                    "incompatible release test entries".into(),
                ));
            }
            checked &= cursor_publication::checked(&store, options.compiler, other.root)?;
            tests.push(TestRoot {
                identity: identity.clone(),
                decl,
                recipe: other.root,
            });
            sources.extend(other.recipe.sources);
            prepared.extend(other.recipe.prepared);
            toolchain.extend(other.recipe.toolchain);
            let addresses = Arc::make_mut(&mut self.addresses);
            for (id, unit) in other.units {
                let address = other.addresses[&id];
                if addresses
                    .insert(id.clone(), address)
                    .is_some_and(|prior| prior != address)
                {
                    return Err(NativeStop::Entry(format!(
                        "conflicting test body for {}",
                        id.definition
                    )));
                }
                if id == identity || !self.units.contains_key(&id) {
                    self.units.insert(id, unit);
                }
            }
        }
        self.recipe.sources = sources.into_iter().collect();
        if self
            .recipe
            .sources
            .windows(2)
            .any(|pair| pair[0].path == pair[1].path)
        {
            return Err(NativeStop::Entry(
                "conflicting contents for a source file".into(),
            ));
        }
        self.recipe.prepared = prepared.into_iter().collect();
        self.recipe.toolchain = toolchain.into_iter().collect();
        self.checked_source = checked;
        let std = self.std_for_entries(options, library, &tests)?;
        self.assemble_entries(options, counters, std, library, &tests)
    }
}
