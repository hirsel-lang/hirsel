use super::Error;
use super::packed_place::projection::Projection;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_core_ids::ContentHash;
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
    wire: Vec<u8>,
}

pub(super) struct StartupSource<'a> {
    pub code: &'a Path,
    pub root: ObjectRef,
    pub decoded_bytes: u64,
    pub wire: Vec<u8>,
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
        code: &'a Path,
        root: ObjectRef,
        decoded_bytes: u64,
    ) -> Result<(&AdmittedPacked, StartupSource<'a>), Error> {
        let admitted = self.get_or_load_with(code, root, decoded_bytes, || {
            let p = admit_packed(code, root, decoded_bytes)?;
            Ok(AdmittedPacked {
                plan: p.plan,
                recipe: p.serving.ok_or("the release is no Place")?,
                wire: p.wire,
            })
        })?;
        Ok((
            admitted,
            StartupSource {
                code,
                root,
                decoded_bytes,
                wire: admitted.wire.clone(),
            },
        ))
    }

    fn get_or_load_with(
        &mut self,
        code: &Path,
        root: ObjectRef,
        decoded_bytes: u64,
        load: impl FnOnce() -> Result<AdmittedPacked, Error>,
    ) -> Result<&AdmittedPacked, Error> {
        let key = AdmittedKey {
            code: code.to_owned(),
            root: root.hash,
            root_len: root.len,
            decoded_bytes,
        };
        if !self.entries.contains_key(&key) {
            let loaded = load()?;
            if self.entries.len() >= ADMITTED_CACHE_LIMIT {
                self.entries.clear();
            }
            self.entries.insert(key.clone(), loaded);
        }
        Ok(self.entries.get(&key).expect("admitted above"))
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

pub fn dev_pack_service_refusal(
    services: &hirsel_host_tools::launch::Services,
) -> Option<&'static str> {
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
pub(crate) fn packed_serving<R>(
    code: &Path,
    root: ObjectRef,
    decoded_bytes: u64,
    serve: impl FnOnce(&mut super::packed_place::Serving<'_>) -> Result<R, String>,
) -> Result<R, Error> {
    let limits = admission_limits(root, decoded_bytes)?;

    let store = CodeStore::new(code);
    let (frame, limits) = super::packed_place::recipe_frame(&store, root.hash, &limits)?;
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

pub(crate) fn admit_packed(
    code: &Path,
    root: ObjectRef,
    decoded_bytes: u64,
) -> Result<Projection, Error> {
    packed_serving(code, root, decoded_bytes, |s| s.recipes())
}
