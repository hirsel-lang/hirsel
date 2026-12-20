use super::{CodeStore, ContentHash, File, ObjectRef, PathBuf, dev_pack_service_refusal};
use crate::launcher::{Artifact, Image, PackedRelease, sealed};
use hirsel_code_admission::ObjectKind;
use hirsel_code_admission::limits;

use hirsel_core_layout::driver_abi::release::{DRIVER_RELEASE_RECIPE_MAGIC, DriverReleaseRecipe};
use std::io::Read;

const DRIVER_RELEASE_HOLD: &str = "a driver release is admitted only with its installed provider's evidence and the operator's approval";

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
    services: hirsel_host_tools::launch::Services,
    sealed: Vec<sealed::Entry>,
    recipe: hirsel_mod::ServingRecipe,
}

impl DevAdmission {
    pub fn check(code: PathBuf, hash: ContentHash) -> Result<Self, String> {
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
        let release = super::admitted::packed_serving(&code, root, decoded_bytes, |s| {
            let p = s.recipes()?;
            s.startup(None)?;
            Ok(p)
        })
        .map_err(|e| e.to_string())?;
        let services = crate::launch_config::services(&release.plan)?;
        if let Some(why) = dev_pack_service_refusal(&services) {
            return Err(why.into());
        }
        let recipe = release.serving.ok_or("the release is no Place")?;
        let n_place = release.n_place;
        let sealed = sealed::Entry::packed_recipe(&release.grants).map_err(|e| e.to_string())?;
        Ok(Self {
            code,
            root,
            decoded_bytes,
            n_place,
            services,
            sealed,
            recipe,
        })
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

    pub fn bind(
        self,
        admission: DevAdmission,
    ) -> Result<(Image, hirsel_mod::ServingRecipe), String> {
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
        Ok((image, admission.recipe))
    }
}
