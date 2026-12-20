use crate::finite::Failure;
use crate::operator;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};

pub(super) fn trusted_path(path: &Path, uid: u32) -> Result<(), Failure> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(Failure::context("expected an absolute path without '..'"));
    }
    for parent in path.ancestors().skip(1) {
        let meta = fs::symlink_metadata(parent).map_err(Failure::context)?;
        if !meta.is_dir() {
            return Err(Failure::context(format!(
                "untrusted directory {}",
                parent.display()
            )));
        }
        if meta.uid() != uid && meta.uid() != 0 {
            let config_dir = if parent.file_name().is_some_and(|name| name == "hirsel") {
                parent.parent()
            } else {
                operator::installed_config_hint(parent, meta.uid())
            };
            let detail = match operator::service_user_hint(uid, meta.uid(), config_dir) {
                Some(hint) => format!("untrusted directory {}: {hint}", parent.display()),
                None => format!("untrusted directory {}", parent.display()),
            };
            return Err(Failure::context(detail));
        }
        if meta.mode() & 0o022 != 0 && !(meta.uid() == 0 && meta.mode() & 0o1000 != 0) {
            return Err(Failure::context(format!(
                "untrusted directory {}",
                parent.display()
            )));
        }
        if super::test_root::is_ceiling(parent) {
            break;
        }
    }
    Ok(())
}
