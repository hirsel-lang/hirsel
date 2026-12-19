use super::*;
#[path = "inputs.rs"]
mod inputs;
use hirsel_core_driver::prelude::*;
use hirsel_driver_fixtures::recording::{
    RL7_UNITS, rl8_root_frames, u4_patched, u4_replay, u4_take_to_99, unit_streams,
};
use hirsel_driver_fixtures::{
    PACKAGE_D, PACKAGE_MAIN, PACKAGE_X, PACKAGE_X_SOURCE, PACKAGE_Y, PACKAGE_Y_SOURCE,
    PROP_LAW_PACKAGE, appending_driver, http_reply_bytes, observed_tape_run, package_bundle,
    package_entry, tape_run,
};
use inputs::{env_record_runtime, native_options, source_request, standalone_options};

use hirsel_driver_fixtures::{assert_not_started, run_clean};
use hirsel_native_fixtures::{
    PackageLaw,
    process::{start_resident, stop_resident},
};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::write(target, std::fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

fn object_request(source: &str, dir: &Path, store: &str) -> CheckRequest {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut request = source_request(source, dir);
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    request.store = dir.join(store);
    request
}

fn stored_objects(store: &Store) -> Vec<ContentHash> {
    use object::{Object, ObjectKind, ObjectSection};
    let code = |bytes: &[u8]| {
        object::File::parse(bytes).is_ok_and(|file| {
            file.kind() == ObjectKind::Relocatable
                && file.sections().any(|s| {
                    s.name()
                        .is_ok_and(|name| name.starts_with(".text") || name == "__text")
                        && s.file_range().is_some_and(|(_, size)| size > 0)
                })
        })
    };
    let blob = crate::store::kind::BLOB;
    let names = store.blob_names().into_iter();
    names
        .filter(|&name| store.get_entry(blob, name).is_some_and(|b| code(&b)))
        .collect()
}

include!("prof_native.rs");
include!("prof_release_bundle.rs");
include!("foreign_thunk_native.rs");
#[path = "fault_fixture.rs"]
mod fault_fixture;
include!("provider_m3_native.rs");
include!("startup_native.rs");
include!("installed_exec_native.rs");
include!("test_run_suite.rs");
#[path = "store_recovery.rs"]
mod store_recovery;
include!("shared_store_race_native.rs");
include!("std_release_native.rs");
include!("release_partition_native.rs");
include!("installed_packed_std_native.rs");
include!("link_input_native.rs");
include!("link_closure_native.rs");
include!("recording_build_native.rs");
include!("tls_serve_native.rs");
include!("https_serve_native.rs");
include!("public_reach_native.rs");
include!("build_identity.rs");
