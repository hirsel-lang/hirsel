use hirsel_driver_fixtures::{
    PACKAGE_MAIN, PACKAGE_W, PACKAGE_X, PACKAGE_X_SOURCE, PACKAGE_Y, PACKAGE_Y_SOURCE,
    package_bundle, package_entry,
};
use hirsel_native_fixtures::PackageLaw;
use hirsel_test_platform::process::{peak_kib, peak_rss};

#[allow(dead_code)]
#[path = "../../../hirsel-bundled/build/vendor.rs"]
mod vendor;

mod package_add_laws {
    include!("../package_add/laws.rs");
    include!("../package_add/laws_selection.rs");
    include!("../package_add/laws_update_audit.rs");
    include!("../package_add/laws_remove.rs");
    include!("../package_add/laws_workspace.rs");
    include!("../package_add/laws_git.rs");
    include!("../package_add/laws_git_fetch.rs");
    include!("../package_add/laws_git_bounds.rs");
    include!("../package_add/laws_git_add.rs");
    include!("../package_add/laws_git_locked.rs");
    include!("../package_add/laws_pins.rs");
    include!("../package_add/laws_test_dependencies.rs");
}
