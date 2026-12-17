use super::*;

pub(super) struct TestRoot {
    pub(super) identity: Identity,
    pub(super) decl: EntryDecl,
    pub(super) recipe: ContentHash,
}

impl Publication {
    fn reaches_cursors(&self) -> bool {
        self.addresses
            .keys()
            .any(|id| hirsel_core_ir::paired_work::cursor_definition(&id.definition))
    }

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
        let authorize_cursors = |publication: &Self| -> Result<(bool, bool), NativeStop> {
            if !publication.reaches_cursors() {
                return Ok((false, true));
            }
            let authorized = publication.checked_source
                || cursor_publication::checked(&store, options.compiler, publication.root)?;
            Ok((true, authorized))
        };
        let (mut any_cursor, mut all_authorized) = authorize_cursors(&self)?;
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
            let (other_cursor, other_authorized) = authorize_cursors(&other)?;
            any_cursor |= other_cursor;
            all_authorized &= other_authorized;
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
        self.checked_source = any_cursor && all_authorized;
        let std = self.std_for_entries(options, library, &tests)?;
        self.assemble_entries(options, counters, std, library, Entries::Tests(&tests))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_release_harness_authorizes_cursor_entries_without_laundering_untrusted_ones() {
        use crate::code_admission::limits::local_admission_limits;
        use std::fs;
        use std::process::Command;

        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        fs::create_dir(&app).unwrap();
        fs::write(
            app.join("main.hirsel"),
            r#"
type Rows { xs: List[u64] }
fn check_clone(val: u64) -> Result[(), ()] {
    let mut xs: List[u64] = list.with_capacity(1025)
    list.fill(mut xs, 1025, val)
    let rows = Rows(xs: take xs)
    let other: Rows = clone(rows)
    assert(other.xs[1024] == val)
    Ok(())
}
@test
fn plain() -> Result[(), ()] {
    assert(1u64 + 1u64 == 2u64)
    Ok(())
}
@test
fn plain_two() -> Result[(), ()] {
    assert(2u64 + 2u64 == 4u64)
    Ok(())
}
@test
fn clones() -> Result[(), ()] {
    check_clone(37u64)
}
@test
fn clones_other() -> Result[(), ()] {
    check_clone(41u64)
}
fn main() -> Result[(), ()] {
    Ok(())
}
"#,
        )
        .unwrap();
        let libraries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
        let request =
            crate::CheckRequest::program(&app, &libraries, &dir.path().join("store")).unwrap();
        let compiler = hirsel_compiler_id::IDENTITY;
        let product = crate::Driver::new(compiler)
            .check(request, &mut crate::Meter::new(false))
            .unwrap();
        let test = |name: &str| {
            product
                .tests()
                .find(|path| path.0.name == name)
                .unwrap()
                .clone()
        };
        let mut options = crate::test_fixtures::native_options(compiler, Backend::Llvm, dir.path());
        options.codegen = hirsel_core_ids::CodegenProfile::Speed;
        let store = CodeStore::new(dir.path().join("published"));
        let publish = |name: &str, opts: &NativeOptions| {
            let entry = test(name);
            let reached = product.reachable_recipe(&entry, opts).unwrap();
            let (root, _) = product
                .publish_recipe(&entry, &reached, opts, &store, 0)
                .unwrap();
            root
        };
        let plain_root = publish("plain", &options);
        let plain_two_root = publish("plain_two", &options);
        let clones_root = publish("clones", &options);
        let mut other_publisher = options.clone();
        other_publisher.cas = dir.path().join("other-publisher-cas");
        let untrusted_clones_root = publish("clones_other", &other_publisher);
        drop(product);
        drop(store);

        let store = CodeStore::new(dir.path().join("published"));
        let local = Store::cas(&options.cas).unwrap();
        assert!(!cursor_publication::checked(&local, compiler, plain_root).unwrap());
        assert!(!cursor_publication::checked(&local, compiler, plain_two_root).unwrap());
        assert!(cursor_publication::checked(&local, compiler, clones_root).unwrap());
        assert!(!cursor_publication::checked(&local, compiler, untrusted_clones_root).unwrap());

        let open =
            |root| Publication::open(compiler, &store, root, &local_admission_limits()).unwrap();
        let run_selectors = |executable: &Path, count: usize| {
            for index in 0..count {
                let selector = crate::native_entry::test_selector(index).unwrap();
                let status = Command::new(executable).arg(selector).status().unwrap();
                assert!(status.success(), "selector {index} failed: {status}");
            }
        };

        for (name, first, second) in [
            ("plain-then-clone", plain_root, clones_root),
            ("clone-then-plain", clones_root, plain_root),
            ("plain-pair", plain_root, plain_two_root),
        ] {
            let mut opts = options.clone();
            opts.output = dir.path().join(name);
            let built = open(first)
                .assemble_test_harness(
                    &opts,
                    Default::default(),
                    None,
                    [Ok(open(second))].into_iter(),
                )
                .unwrap();
            run_selectors(&built.executable, 2);
        }

        let mut unrelated = options.clone();
        unrelated.cas = dir.path().join("unrelated-cas");
        unrelated.output = dir.path().join("refused-unrelated");
        let err = open(plain_root)
            .assemble_test_harness(
                &unrelated,
                Default::default(),
                None,
                [Ok(open(clones_root))].into_iter(),
            )
            .err()
            .expect("missing receipt must refuse");
        assert!(
            err.to_string().contains("untrusted core work cursor"),
            "{err:?}"
        );
        assert!(!unrelated.output.exists());

        for (name, first, second) in [
            ("launder-trusted-first", clones_root, untrusted_clones_root),
            (
                "launder-untrusted-first",
                untrusted_clones_root,
                clones_root,
            ),
            ("plain-plus-untrusted", plain_root, untrusted_clones_root),
        ] {
            let mut opts = options.clone();
            opts.output = dir.path().join(name);
            let err = open(first)
                .assemble_test_harness(
                    &opts,
                    Default::default(),
                    None,
                    [Ok(open(second))].into_iter(),
                )
                .err()
                .expect("untrusted cursor entry must refuse");
            assert!(
                err.to_string().contains("untrusted core work cursor"),
                "{name}: {err:?}"
            );
            assert!(!opts.output.exists(), "{name}: output must not exist");
        }
    }
}
