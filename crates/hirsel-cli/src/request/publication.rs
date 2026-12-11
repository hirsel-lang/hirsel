//! A Hub template's build (launch.md "Published source"): with `HIRSEL_PUBLISH_EVIDENCE`
//! naming the launcher's receipt directory, `hirsel build --emit recipe --frozen` checks the
//! production and gate variants of the frozen workspace against the sealed package store
//! alone, publishes the production recipe and writes the compiler's `RootEvidence` beside
//! the public publish body it was given. No other build path issues a receipt.
use super::packages::{self, PackageInput};
use hirsel_core_driver::code_store::{
    CodeStore, PUBLISH_APPROVALS, PUBLISH_BODY, PUBLISH_EVIDENCE, PUBLISH_RECEIPT, PUBLISH_SUPPLIED,
};
use hirsel_core_driver::{Driver, Meter, NativeOptions, publication_proof::Variant};
use hirsel_core_ids::ContentHash;
use hirsel_pkg::root_evidence::Submission;
use hirsel_pkg_registry::package_resolve::Resolution;
use hirsel_pkg_registry::package_sources::PackageSources;
use std::error::Error;
use std::path::{Path, PathBuf};

pub(super) struct Request {
    dir: PathBuf,
    store: PackageSources,
}

/// A receipt is only ever produced by a frozen recipe build over a discovered workspace.
pub(super) fn requested(
    command: &str,
    emit_recipe: bool,
    input: &PackageInput,
) -> Result<Option<Request>, Box<dyn Error>> {
    let Some(dir) = std::env::var_os(PUBLISH_EVIDENCE) else {
        return Ok(None);
    };
    match input {
        PackageInput::Discover(mode, Ok(store))
            if command == "build"
                && emit_recipe
                && *mode == hirsel_pkg::package_lock::Mode::FROZEN =>
        {
            Ok(Some(Request {
                dir: dir.into(),
                store: store.clone(),
            }))
        }
        _ => Err(format!("{PUBLISH_EVIDENCE} needs a frozen build --emit recipe").into()),
    }
}

impl Request {
    /// Publish the checked production variant and write its receipt; the recipe root is
    /// the one the receipt names.
    pub(super) fn publish(
        self,
        compiler: hirsel_core_ids::CompilerIdentity,
        directory: &Option<PathBuf>,
        mut options: NativeOptions,
        (code, n_place): (&CodeStore, Option<u64>),
        store: &Path,
        meter: &mut Meter,
    ) -> Result<ContentHash, Box<dyn Error>> {
        let directory = directory.as_deref().ok_or("publication needs a package")?;
        let n_place = n_place.unwrap_or(crate::launch_settings::PLACE_DEFAULT_BYTES);
        let body = std::fs::read(self.dir.join(PUBLISH_BODY))?;
        let roots = std::fs::read(self.dir.join(PUBLISH_SUPPLIED))?;
        let (supplied, remainder) = roots.as_chunks::<32>();
        if !remainder.is_empty() {
            return Err("publication supplied file has a partial package root".into());
        }
        let tree = Submission::parse(&body)?.with_supplied(supplied);
        let approvals = std::fs::read(self.dir.join(PUBLISH_APPROVALS))?;
        let (approved, remainder) = approvals.as_chunks::<32>();
        if !remainder.is_empty() {
            return Err("publication approval file has a partial package root".into());
        }
        let workspace = || {
            packages::discover(directory, None, None)?
                .ok_or_else(|| Box::<dyn Error>::from("publication source has no workspace"))
        };
        let production = Resolution::resolve(workspace()?, self.store.clone(), true)?;
        let selected = packages::selected(&production.workspace, None)?;
        hirsel_core_driver::request_record::Request::new(
            "build",
            (false, false, false),
            Some(&mut options),
        )?;
        let mut driver = Driver::new(compiler);
        let gate = {
            let gate = Resolution::resolve_tests(workspace()?, self.store, true)?;
            // Only the gate evidence is needed during production checking and lowering.
            driver
                .check_publication_variant(&tree, &gate, &selected, true, store, meter)
                .map(Variant::into_evidence)
        };
        hirsel_core_driver::working_sets::release_unused_pages();
        let production =
            driver.check_publication_variant(&tree, &production, &selected, false, store, meter)?;
        let (root, evidence) =
            production.publish(&gate?, &tree, &options, code, n_place, approved)?;
        std::fs::write(self.dir.join(PUBLISH_RECEIPT), evidence.encode()?)?;
        Ok(root)
    }
}
