use super::{
    CodeStore, ContentHash, File, ObjectRef, PathBuf, admit_packed, dev_pack_service_refusal,
};
use crate::driver_release::{
    AdmittedDriver, Approval, DriverAuthority, DriverRefusal, Installation, ServedRoots,
};
use crate::launcher::{Artifact, Image, PackedRelease, sealed};
use hirsel_code_admission::ObjectKind;
use hirsel_code_admission::limits;
use hirsel_core_driver::code_admission::DevFrames;
use hirsel_core_ids::CompilerIdentity;
use hirsel_core_layout::driver_abi::release::{DRIVER_RELEASE_RECIPE_MAGIC, DriverReleaseRecipe};
use std::io::Read;
use std::path::Path;

/// Why a well-formed driver release is not served as a Place: release
/// admission takes the installed provider's evidence and the operator's
/// approval, never the release's own word, through [`DevDriverAdmission`]
/// (DRV-4).
const DRIVER_RELEASE_HOLD: &str = "a driver release is admitted only with its installed provider's evidence and the operator's approval";

/// The driver release recipe stored at `root`, if the recipe there is one.
pub fn driver_release(
    code: &Path,
    root: ContentHash,
) -> Option<Result<Box<DriverReleaseRecipe>, String>> {
    read_driver_release(CodeStore::new(code).open(ObjectKind::Recipe, root).ok()?)
}

fn read_driver_release(mut object: impl Read) -> Option<Result<Box<DriverReleaseRecipe>, String>> {
    let magic = DRIVER_RELEASE_RECIPE_MAGIC.as_bytes();
    let mut head = [0; 1 + DRIVER_RELEASE_RECIPE_MAGIC.len()];
    object.read_exact(&mut head).ok()?;
    if usize::from(head[0]) != magic.len() || head[1..] != *magic {
        return None;
    }
    let mut bytes = head.to_vec();
    let read = object.read_to_end(&mut bytes);
    Some(
        read.map_err(|error| error.to_string())
            .and_then(|_| DriverReleaseRecipe::decode(&bytes).map_err(|e| format!("{e:?}")))
            .map(Box::new),
    )
}

pub struct DevAdmission {
    code: PathBuf,
    root: ObjectRef,
    decoded_bytes: u64,
    n_place: u64,
    services: hirsel_launch::Services,
    sealed: Vec<sealed::Entry>,
    recipe: hirsel_mod::ServingRecipe,
    target: String,
}

impl DevAdmission {
    pub fn check(
        identity: CompilerIdentity,
        code: PathBuf,
        hash: ContentHash,
        mut frames: Option<&mut DevFrames>,
    ) -> Result<Self, String> {
        let object = CodeStore::new(&code)
            .open(ObjectKind::Recipe, hash)
            .map_err(|e| format!("recipe: {e}"))?;
        let root = ObjectRef {
            hash,
            len: object.len(),
        };
        if let Some(driver) = read_driver_release(object) {
            driver?;
            return Err(DRIVER_RELEASE_HOLD.into());
        }
        let decoded_bytes = limits::control_limits().decoded_bytes as u64;
        let (release, plan) =
            admit_packed(identity, &code, root, decoded_bytes, frames.as_deref_mut())
                .map_err(|error| error.to_string())?;
        let services = hirsel_core_driver::native_entry::launch_config::services(&plan);
        if let Some(why) = dev_pack_service_refusal(&services) {
            return Err(why.into());
        }
        let recipe = release
            .serving_recipe()
            .map_err(|e| e.to_string())?
            .ok_or("the release is no Place")?;
        let n_place = release.recipe().launch.n_place;
        let sealed = sealed::Entry::packed_recipe(&release.recipe().launch.grants)
            .map_err(|e| e.to_string())?;
        release.checked_startup(frames).map_err(|e| e.to_string())?;
        Ok(Self {
            code,
            root,
            decoded_bytes,
            n_place,
            services,
            sealed,
            recipe,
            target: plan.target,
        })
    }
}

/// Why a dev driver release was not admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevDriverRefusal {
    /// The root names no driver release recipe, or a malformed one.
    Recipe(String),
    /// The module cannot be read or names another release.
    Module(String),
    Driver(DriverRefusal),
}

/// A driver release recipe the installed provider and the operator's approval
/// vouch for, before its module exists.
pub struct DevDriverAdmission {
    root: ContentHash,
    recipe: Box<DriverReleaseRecipe>,
    vouched: (Installation, Approval),
}

impl DevDriverAdmission {
    /// Check the driver release recipe at `hash` in the supervisor's store
    /// against `authority`, which never comes from the recipe.
    pub fn check(
        code: &Path,
        hash: ContentHash,
        authority: &DriverAuthority,
    ) -> Result<Self, DevDriverRefusal> {
        let recipe = driver_release(code, hash)
            .ok_or_else(|| DevDriverRefusal::Recipe("the root is no driver release".into()))?
            .map_err(DevDriverRefusal::Recipe)?;
        let vouched = (authority.vouch(&recipe.inventory)).map_err(DevDriverRefusal::Driver)?;
        Ok(Self {
            root: hash,
            recipe,
            vouched,
        })
    }

    pub fn recipe(&self) -> &DriverReleaseRecipe {
        &self.recipe
    }
}

/// The launcher names the module by its head and block table. The pack host
/// verifies the blocks against this digest on open.
pub struct DevModule {
    path: PathBuf,
    root: ContentHash,
    digest: [u8; 32],
}

impl DevModule {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let (header, digest) = File::open(&path)
            .map_err(hirsel_mod::Refused::from)
            .and_then(|file| hirsel_mod::named(&file))
            .map_err(|e| format!("module: {e:?}"))?;
        Ok(Self {
            path,
            root: header.coreir,
            digest: digest.0,
        })
    }

    pub fn root(&self) -> ContentHash {
        self.root
    }

    /// Admit the module of a vouched driver release serving `roots` in the
    /// loader's `pool`.
    pub fn bind_driver(
        self,
        admission: DevDriverAdmission,
        roots: &[String],
        pool: u64,
    ) -> Result<AdmittedDriver, DevDriverRefusal> {
        if self.root != admission.root {
            return Err(DevDriverRefusal::Module(
                "the module names another release".into(),
            ));
        }
        let module = std::fs::read(&self.path)
            .map_err(|error| DevDriverRefusal::Module(error.to_string()))?;
        let inventory = &admission.recipe.inventory;
        let served = ServedRoots {
            roots: roots.to_vec(),
            projections: (inventory.projections.iter())
                .filter(|p| roots.contains(&p.root))
                .cloned()
                .collect(),
            imports: inventory.imports.clone(),
        };
        AdmittedDriver::admit(
            inventory,
            admission.vouched,
            (module, ContentHash(self.digest)),
            served,
            pool,
        )
        .map_err(DevDriverRefusal::Driver)
    }

    pub fn bind(
        self,
        admission: DevAdmission,
    ) -> Result<(Image, hirsel_mod::ServingRecipe, String), String> {
        if self.root != admission.root.hash {
            return Err("the module names another release".into());
        }
        let image = Image {
            digest: self.digest,
            n_place: admission.n_place,
            place: true,
            sealed: admission.sealed,
            artifact: Artifact::Packed(PackedRelease {
                code: admission.code,
                root: admission.root,
                decoded_bytes: admission.decoded_bytes,
                module: self.path,
            }),
            services: admission.services,
            assembly: self.digest,
            recipe: (self.root.0 != [0; 32]).then_some(self.root.0),
            recording: false,
            prefix: Vec::new(),
            edge: None,
            env: None,
        };
        Ok((image, admission.recipe, admission.target))
    }
}
