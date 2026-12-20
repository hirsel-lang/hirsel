use std::io;
use std::path::PathBuf;

fn package_cache_in(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> io::Result<PathBuf> {
    if let Some(path) = env("HIRSEL_CACHE_DIR") {
        return match PathBuf::from(path) {
            path if path.is_absolute() => Ok(path.join("packages")),
            _ => Err(io::Error::other("HIRSEL_CACHE_DIR must be absolute")),
        };
    }
    crate::dirs::cache_home_in(env)
        .map(|base| base.join("hirsel/packages"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Hirsel's user cache needs an absolute HIRSEL_CACHE_DIR, XDG_CACHE_HOME or HOME",
            )
        })
}

pub fn package_cache() -> io::Result<PathBuf> {
    package_cache_in(|name| std::env::var_os(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_cache_honors_hirsel_cache_dir() {
        let lookup = |pairs: &[(&str, &str)]| {
            let map: std::collections::BTreeMap<_, _> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), std::ffi::OsString::from(v)))
                .collect();
            move |name: &str| map.get(name).cloned()
        };

        let root = package_cache_in(lookup(&[
            ("HIRSEL_CACHE_DIR", "/opt/hirsel-cache"),
            ("XDG_CACHE_HOME", "/var/cache/xdg"),
            ("HOME", "/home/alice"),
        ]))
        .unwrap();
        assert_eq!(root, PathBuf::from("/opt/hirsel-cache/packages"));
        let relative = package_cache_in(lookup(&[
            ("HIRSEL_CACHE_DIR", "relative/cache"),
            ("XDG_CACHE_HOME", "/var/cache/xdg"),
        ]))
        .err()
        .unwrap();
        assert_eq!(relative.to_string(), "HIRSEL_CACHE_DIR must be absolute");

        let xdg = package_cache_in(lookup(&[
            ("XDG_CACHE_HOME", "/var/cache/xdg"),
            ("HOME", "/home/alice"),
        ]))
        .unwrap();
        assert_eq!(xdg, PathBuf::from("/var/cache/xdg/hirsel/packages"));

        let home = package_cache_in(lookup(&[
            ("XDG_CACHE_HOME", "relative/ignored"),
            ("HOME", "/home/alice"),
        ]))
        .unwrap();
        assert_eq!(home, PathBuf::from("/home/alice/.cache/hirsel/packages"));

        let missing = package_cache_in(lookup(&[])).err().unwrap();
        assert_eq!(missing.kind(), io::ErrorKind::InvalidInput);
    }
}
