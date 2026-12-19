use hirsel_core_driver::test_fixtures::native_options;
use hirsel_core_driver::{native::Backend, native::Link};
use hirsel_driver_fixtures::{PACKAGE_X, http_reply_bytes};
use hirsel_native_fixtures::PackageLaw;
use hirsel_native_fixtures::process::{start_resident, stop_resident};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
pub(crate) mod process {
    use hirsel_native_fixtures::process::CHILD_MARK;
    #[test]
    #[ignore = "explicit native integration target"]
    fn request_child() {
        let Some(args) = std::env::var_os("REQUEST_CHILD_ARGS") else {
            return;
        };
        let args: Vec<String> = serde_json::from_str(args.to_str().unwrap()).unwrap();
        hirsel_core_eval::validate::install();
        use std::io::Write;
        std::io::stdout().write_all(CHILD_MARK.as_bytes()).unwrap();
        std::io::stdout().flush().unwrap();
        std::io::stderr().write_all(CHILD_MARK.as_bytes()).unwrap();
        if std::env::var_os("REQUEST_CHILD_NO_STDIN").is_some() {
            // SAFETY: this isolated request owns its inherited stdin descriptor.
            unsafe { libc::close(libc::STDIN_FILENO) };
        }
        crate::request::main(hirsel_compiler_id::IDENTITY, args)
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn resident_child() {
    if std::env::var_os("RESIDENT_CHILD").is_none()
        && std::env::var_os("HIRSEL_RESIDENT_INHERIT").is_none()
    {
        return;
    }
    // SAFETY: no other thread of this child reads or writes the environment yet.
    unsafe { std::env::remove_var("RESIDENT_CHILD") };
    let mut args = vec!["serve".to_owned()];
    if let Some(serve) = std::env::var_os("RESIDENT_CHILD_SERVE") {
        args.extend(serde_json::from_str::<Vec<String>>(serve.to_str().unwrap()).unwrap());
    }
    crate::request::main(hirsel_compiler_id::IDENTITY, args)
}
mod app_bundle_law;
mod dev_laws;
include!("../test_run_namespace_native.rs");
include!("../test_run_deploy_native.rs");
include!("../driver_launch_native.rs");
include!("../recording_desk_native.rs");
include!("../recording_exec_native.rs");

use hirsel_driver_fixtures::recording::rl8_root_frames;
fn env_record_runtime() -> PathBuf {
    hirsel_driver_fixtures::record_runtime(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}
