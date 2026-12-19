use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(in crate::launcher) fn path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").expect("installed archives"))
        .canonicalize()
        .unwrap()
}

pub(in crate::launcher) fn isolated_install(root: &Path) -> PathBuf {
    let seed = path();
    let prefix = root.join("install");
    // Give the launcher and compiler distinct executable identities. The remaining
    // registered inputs are immutable and can stay in the shared installation.
    fs::create_dir_all(prefix.join("libexec/hirsel")).unwrap();
    for (dir, executable) in [("", "hirsel"), ("libexec/hirsel", "pack_host")] {
        for entry in fs::read_dir(seed.join(dir)).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            let destination = prefix.join(dir).join(&name);
            if name == executable {
                fs::copy(entry.path(), destination).unwrap();
            } else if dir == "libexec/hirsel" && (name == "hirsel-native" || name == "toolchain") {
                native_owned(&entry.path(), &destination);
            } else if name != "libexec" {
                std::os::unix::fs::symlink(entry.path(), destination).unwrap();
            }
        }
    }
    prefix
}

// The native CLI opens its image and `toolchain/` only as single-link files this user owns,
// mode 0500 or 0400. Remote execution shares test inputs as 0555 and 0444 hard links.
fn native_owned(from: &Path, to: &Path) {
    let script =
        r#"cp -R "$1" "$2" && chmod -R u+w,go-rwx "$2" && find "$2" -type f -exec chmod u-w {} +"#;
    let status = Command::new("sh")
        .args(["-c", script, "sh"])
        .arg(from)
        .arg(to)
        .status();
    assert!(status.unwrap().success());
}

fn stage_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for item in std::fs::read_dir(from).unwrap() {
        let item = item.unwrap();
        let src = std::fs::canonicalize(item.path()).unwrap();
        let dst = to.join(item.file_name());
        if src.is_dir() {
            stage_tree(&src, &dst);
        } else if std::fs::hard_link(&src, &dst).is_err() {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

pub(in crate::launcher) fn in_installed_harness(test: &str) -> bool {
    const CHILD: &str = "HIRSEL_INSTALLED_LAW_CHILD";
    if std::env::var_os(CHILD).is_some_and(|name| name == test) {
        return true;
    }
    let scratch = std::env::var_os("XDG_CACHE_HOME")
        .and_then(|d| {
            let _ = std::fs::create_dir_all(&d);
            tempfile::tempdir_in(d).ok()
        })
        .unwrap_or_else(|| tempfile::tempdir().unwrap());
    let install = path();
    for item in std::fs::read_dir(install).unwrap() {
        let item = item.unwrap();
        let name = item.file_name();
        if name == "hirsel" {
            continue;
        }
        let src = std::fs::canonicalize(item.path()).unwrap();
        let dst = scratch.path().join(&name);
        if name == "core-packages" || name == "libexec" {
            std::os::unix::fs::symlink(&src, &dst).unwrap();
            continue;
        }
        if src.is_dir() {
            stage_tree(&src, &dst);
        } else if std::fs::hard_link(&src, &dst).is_err() {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
    let exe = scratch.path().join("hirsel");
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let output = Command::new(exe)
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, test)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}
