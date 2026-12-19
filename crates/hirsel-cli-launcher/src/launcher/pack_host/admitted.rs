use super::Error;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_core_driver::native::recipe_build::PackedLaunchProof;
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_core_ir::release_recipe::ObjectRef;
use hirsel_core_net::LaunchPlan;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ADMITTED_CACHE_LIMIT: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AdmittedKey {
    code: PathBuf,
    root: ContentHash,
    root_len: u64,
    decoded_bytes: u64,
}

pub(super) struct AdmittedPacked {
    pub(super) plan: LaunchPlan,
    pub(super) recipe: hirsel_mod::ServingRecipe,
}

// Only the install that read the listed inputs may reuse them. A cache hit
// still checks the current store when asked for development authority.
pub(super) enum StartupSource<'a> {
    Loaded(Box<PackedLaunchProof>),
    Cached {
        compiler: CompilerIdentity,
        code: &'a Path,
        root: ObjectRef,
        decoded_bytes: u64,
    },
}

pub(super) struct Installed<'a> {
    pub plan: LaunchPlan,
    pub recipe: hirsel_mod::ServingRecipe,
    pub image: super::PackedImage,
    pub live: bool,
    pub source: StartupSource<'a>,
}

#[derive(Default)]
pub(super) struct AdmittedCache {
    entries: BTreeMap<AdmittedKey, AdmittedPacked>,
}

impl AdmittedCache {
    pub(super) fn get_or_load<'a>(
        &mut self,
        compiler: CompilerIdentity,
        code: &'a Path,
        root: ObjectRef,
        decoded_bytes: u64,
    ) -> Result<(&AdmittedPacked, StartupSource<'a>), Error> {
        let (admitted, proof) = self.get_or_load_with(code, root, decoded_bytes, || {
            let proof =
                PackedLaunchProof::read(&CodeStore::new(code), root, decoded_bytes, compiler)?;
            let (recipe, plan) = proof.launch()?;
            Ok((AdmittedPacked { plan, recipe }, Box::new(proof)))
        })?;
        let source = match proof {
            Some(proof) => StartupSource::Loaded(proof),
            None => StartupSource::Cached {
                compiler,
                code,
                root,
                decoded_bytes,
            },
        };
        Ok((admitted, source))
    }

    fn get_or_load_with<P>(
        &mut self,
        code: &Path,
        root: ObjectRef,
        decoded_bytes: u64,
        load: impl FnOnce() -> Result<(AdmittedPacked, P), Error>,
    ) -> Result<(&AdmittedPacked, Option<P>), Error> {
        let key = AdmittedKey {
            code: code.to_owned(),
            root: root.hash,
            root_len: root.len,
            decoded_bytes,
        };
        let proof = if self.entries.contains_key(&key) {
            None
        } else {
            let (loaded, proof) = load()?;
            if self.entries.len() >= ADMITTED_CACHE_LIMIT {
                self.entries.clear();
            }
            self.entries.insert(key.clone(), loaded);
            Some(proof)
        };
        Ok((self.entries.get(&key).expect("admitted above"), proof))
    }
}

impl super::Launch {
    pub(in crate::launcher) fn packed_caller_birth(&self, plan: &LaunchPlan) -> Option<String> {
        use hirsel_core_net::LaunchBinding;
        let class_child_called = plan.parameters.iter().any(|parameter| {
            matches!(
                parameter.binding,
                LaunchBinding::DelegatedPlaces(_) | LaunchBinding::Hub(Some(_))
            )
        });
        self.caller_birth(class_child_called).map(str::to_owned)
    }
}

/// The resident Execution retains its entry arguments, streams and OS bindings.
/// Runner separately resolves the candidate's operation list during HostStage.
/// The slot accounts for replacement limits and the loader admits the target.
pub(super) fn check_launch(
    generation: [u8; 32],
    expected: [u8; 32],
    head: &LaunchPlan,
    next: &LaunchPlan,
) -> Result<(), super::Unstaged> {
    if generation != expected {
        return Err(super::Unstaged::Generation);
    }
    let LaunchPlan {
        parameters,
        net_rules,
        unix_roots,
        env_patterns,
        root_limit: _,
        place_allowance: _,
        accepts_place_links,
        target: _,
    } = head;
    if *parameters != next.parameters
        || *accepts_place_links != next.accepts_place_links
        || *net_rules != next.net_rules
        || *unix_roots != next.unix_roots
        || *env_patterns != next.env_patterns
    {
        return Err(super::Unstaged::LaunchResources);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_admitted(root: ContentHash) -> AdmittedPacked {
        let pinned = || hirsel_mod::PinnedDescriptor {
            identity: vec![1; 32],
            revision: ContentHash([2; 32]),
        };
        let install = || hirsel_mod::InstallEntry {
            member: ContentHash([3; 32]),
            signature: ContentHash([4; 32]),
            descriptor: pinned(),
            waits: false,
        };
        AdmittedPacked {
            plan: LaunchPlan {
                parameters: Vec::new(),
                net_rules: Vec::new(),
                unix_roots: BTreeMap::new(),
                env_patterns: None,
                root_limit: 1 << 20,
                place_allowance: Some(1 << 16),
                accepts_place_links: false,
                target: "x86_64-unknown-linux-gnu".into(),
            },
            recipe: hirsel_mod::ServingRecipe {
                root,
                registration: pinned(),
                factory: pinned(),
                install: install(),
                prepare: install(),
                schema: ContentHash([5; 32]),
            },
        }
    }

    #[test]
    fn only_a_granted_stdout_gets_a_nonterminal_sink_and_replacement_cannot_add_it() {
        use super::super::{Unstaged, serving_stdout};
        use hirsel_core_net::{LaunchBinding, LaunchParameter, MaskedGrant};
        use std::io::Write;
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::MetadataExt;
        let mut plan = fake_admitted(ContentHash([1; 32])).plan;
        assert!(serving_stdout(&plan).unwrap().is_none());
        let output = |kind, granted| LaunchParameter {
            index: 0,
            name: "output".into(),
            binding: LaunchBinding::Masked { kind, granted },
        };
        plan.parameters = vec![
            output(MaskedGrant::Stderr, true),
            output(MaskedGrant::Stdout, false),
        ];
        assert!(serving_stdout(&plan).unwrap().is_none());
        let mut granted = plan.clone();
        granted.parameters[1] = output(MaskedGrant::Stdout, true);
        assert_eq!(
            check_launch([0; 32], [0; 32], &plan, &granted),
            Err(Unstaged::LaunchResources)
        );
        let mut sink = std::fs::File::from(serving_stdout(&granted).unwrap().unwrap());
        let stat = sink.metadata().unwrap();
        let null = std::fs::metadata("/dev/null").unwrap();
        assert_eq!((stat.dev(), stat.ino()), (null.dev(), null.ino()));
        sink.write_all(b"discard").unwrap();
        let mut size = libc::winsize {
            ws_row: 0,
            ws_col: 0,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: the live sink and writable winsize span the ioctl call.
        assert_eq!(
            unsafe { libc::ioctl(sink.as_raw_fd(), libc::TIOCGWINSZ, &raw mut size) },
            -1
        );
        assert_eq!((size.ws_row, size.ws_col), (0, 0));
    }

    #[test]
    fn launch_resources_and_stale_generation_are_independent_of_runner_policy() {
        use super::super::Unstaged;
        use hirsel_core_net::{EnvPatterns, LaunchBinding, LaunchParameter};
        let plan = fake_admitted(ContentHash([1; 32])).plan;
        let mut next = plan.clone();
        next.root_limit *= 2;
        assert_eq!(check_launch([0; 32], [0; 32], &plan, &next), Ok(()));
        assert_eq!(
            check_launch([1; 32], [0; 32], &plan, &next),
            Err(Unstaged::Generation)
        );
        for change in 0..4 {
            let mut changed = next.clone();
            match change {
                0 => changed.accepts_place_links = true,
                1 => changed.parameters.push(LaunchParameter {
                    index: 0,
                    name: "work".into(),
                    binding: LaunchBinding::Dir(Some("work".into())),
                }),
                2 => changed.env_patterns = Some(EnvPatterns::parse("TEST_*").unwrap()),
                _ => {
                    changed.unix_roots.insert("local".into(), "work".into());
                }
            }
            for (head, candidate) in [(&plan, &changed), (&changed, &plan)] {
                assert_eq!(
                    check_launch([0; 32], [0; 32], head, candidate),
                    Err(Unstaged::LaunchResources)
                );
                assert_eq!(
                    check_launch([0; 32], [1; 32], head, candidate),
                    Err(Unstaged::Generation)
                );
            }
        }
    }

    #[test]
    fn admitted_cache_retains_multiple_assemblies_and_separates_bounds() {
        let mut cache = AdmittedCache::default();
        let code = Path::new("/tmp/code");
        let root_a = ObjectRef {
            hash: ContentHash([0xaa; 32]),
            len: 100,
        };
        let root_b = ObjectRef {
            hash: ContentHash([0xbb; 32]),
            len: 200,
        };
        let mut loads = 0usize;

        let fetch =
            |cache: &mut AdmittedCache, loads: &mut usize, root: ObjectRef, decoded: u64| {
                let before = *loads;
                let (admitted, proof) = cache
                    .get_or_load_with(code, root, decoded, || {
                        *loads += 1;
                        Ok((fake_admitted(root.hash), Box::new(*loads)))
                    })
                    .unwrap();
                assert_eq!(
                    proof.as_deref().copied(),
                    (*loads != before).then_some(*loads)
                );
                admitted.recipe.root
            };

        assert_eq!(fetch(&mut cache, &mut loads, root_a, 1024), root_a.hash);
        assert_eq!(fetch(&mut cache, &mut loads, root_b, 1024), root_b.hash);
        assert_eq!(loads, 2);

        for _ in 0..5 {
            assert_eq!(fetch(&mut cache, &mut loads, root_a, 1024), root_a.hash);
            assert_eq!(fetch(&mut cache, &mut loads, root_b, 1024), root_b.hash);
        }
        assert_eq!(loads, 2);

        assert_eq!(fetch(&mut cache, &mut loads, root_a, 512), root_a.hash);
        assert_eq!(loads, 3);
        let root_a_other_len = ObjectRef {
            hash: root_a.hash,
            len: 101,
        };
        assert_eq!(
            fetch(&mut cache, &mut loads, root_a_other_len, 1024),
            root_a.hash
        );
        assert_eq!(loads, 4);

        let err = cache.get_or_load_with::<()>(code, root_a, 1, || Err("over decode bound".into()));
        assert!(err.is_err());
        assert_eq!(fetch(&mut cache, &mut loads, root_a, 1024), root_a.hash);
        assert_eq!(loads, 4);
    }
}

pub fn dev_pack_service_refusal(services: &hirsel_launch::Services) -> Option<&'static str> {
    use hirsel_core_ids::launch::GrantKind;
    if let Some(kind) = services.process_service() {
        return Some(match kind {
            GrantKind::Handover => "Handover requires a dedicated process",
            GrantKind::Cores => "positive Cores requires a dedicated process",
            _ => "the launch service requires a dedicated process",
        });
    }
    services
        .has_places_grants()
        .then_some("the Place has places grants")
}

fn admission_limits(
    root: ObjectRef,
    decoded_bytes: u64,
) -> Result<hirsel_code_admission::AdmissionLimits, Error> {
    Ok(hirsel_code_admission::AdmissionLimits {
        recipe_bytes: usize::try_from(root.len).map_err(|_| "recipe length exceeds the host")?,
        decoded_bytes: usize::try_from(decoded_bytes)
            .map_err(|_| "decoded length exceeds the host")?,
        ..super::local_admission_limits()
    })
}

/// Runs `serve` on the Hirsel serving request for the packed release under `root`.
pub(in crate::launcher) fn packed_serving<R>(
    code: &Path,
    root: ObjectRef,
    decoded_bytes: u64,
    serve: impl FnOnce(&mut super::packed_place::Serving<'_>) -> Result<R, String>,
) -> Result<R, Error> {
    let limits = admission_limits(root, decoded_bytes)?;
    let (frame, limits) =
        super::packed_place::recipe_frame(&CodeStore::new(code), root.hash, &limits)?;
    let installation = hirsel_code_admission::installation::Installed::discover(
        &hirsel_host_tools::compiler_executable()?,
    )?;
    let mut serving = super::packed_place::Serving::new(
        frame,
        root.hash,
        &limits,
        true,
        installation.as_ref().map(|i| i.root.as_path()),
    );
    Ok(serve(&mut serving)?)
}

pub(in crate::launcher) fn admit_packed(
    compiler: hirsel_core_ids::CompilerIdentity,
    code: &std::path::Path,
    root: ObjectRef,
    decoded_bytes: u64,
    frames: Option<&mut hirsel_core_driver::code_admission::DevFrames>,
) -> Result<(super::VerifiedRelease, LaunchPlan), Error> {
    use super::{NativeSemantics, admit_local_serving};
    let store = CodeStore::new(code);
    let limits = admission_limits(root, decoded_bytes)?;
    let release = match frames {
        Some(frames) => frames.admit_serving(compiler, &store, root.hash, &limits)?,
        None => admit_local_serving(compiler, &store, root.hash, &limits, &NativeSemantics)?,
    };
    let admitted = packed_serving(code, root, decoded_bytes, |serving| serving.admit())?;
    Ok((release, admitted.plan))
}
