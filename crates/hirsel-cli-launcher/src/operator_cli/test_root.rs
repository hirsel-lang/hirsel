use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

pub fn operator_test_root() -> tempfile::TempDir {
    let parent = std::env::var_os("HIRSEL_OPERATOR_TEST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .canonicalize()
        .unwrap();
    let root = tempfile::tempdir_in(parent).unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    root
}
