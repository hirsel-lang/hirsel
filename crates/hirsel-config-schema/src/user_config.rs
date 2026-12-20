use std::io;
use std::path::PathBuf;

pub fn path() -> Option<PathBuf> {
    crate::dirs::config_home().map(|base| base.join("hirsel/config.hcfg"))
}

fn cache_root(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> io::Result<PathBuf> {
    if let Some(path) = env("HIRSEL_CACHE_DIR") {
        return match PathBuf::from(path) {
            path if path.is_absolute() => Ok(path),
            _ => Err(io::Error::other("HIRSEL_CACHE_DIR must be absolute")),
        };
    }
    crate::dirs::cache_home_in(env)
        .map(|base| base.join("hirsel"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Hirsel's user cache needs an absolute HIRSEL_CACHE_DIR, XDG_CACHE_HOME or HOME",
            )
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheDir {
    Store,
    Packages,
}

impl CacheDir {
    fn name(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Packages => "packages",
        }
    }

    pub fn path(self) -> io::Result<PathBuf> {
        Ok(cache_root(|name| std::env::var_os(name))?.join(self.name()))
    }
}

pub fn compiler_store() -> io::Result<PathBuf> {
    CacheDir::Store.path()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_root_honors_hirsel_cache_dir_for_every_cache_class() {
        let lookup = |pairs: &[(&str, &str)]| {
            let map: std::collections::BTreeMap<_, _> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), std::ffi::OsString::from(v)))
                .collect();
            move |name: &str| map.get(name).cloned()
        };

        let root = cache_root(lookup(&[
            ("HIRSEL_CACHE_DIR", "/opt/hirsel-cache"),
            ("XDG_CACHE_HOME", "/var/cache/xdg"),
            ("HOME", "/home/alice"),
        ]))
        .unwrap();
        assert_eq!(root, PathBuf::from("/opt/hirsel-cache"));
        assert_eq!(
            root.join(CacheDir::Store.name()),
            PathBuf::from("/opt/hirsel-cache/store")
        );
        assert_eq!(
            root.join(CacheDir::Packages.name()),
            PathBuf::from("/opt/hirsel-cache/packages")
        );
        let relative = cache_root(lookup(&[
            ("HIRSEL_CACHE_DIR", "relative/cache"),
            ("XDG_CACHE_HOME", "/var/cache/xdg"),
        ]))
        .err()
        .unwrap();
        assert_eq!(relative.to_string(), "HIRSEL_CACHE_DIR must be absolute");

        let xdg = cache_root(lookup(&[
            ("XDG_CACHE_HOME", "/var/cache/xdg"),
            ("HOME", "/home/alice"),
        ]))
        .unwrap();
        assert_eq!(xdg, PathBuf::from("/var/cache/xdg/hirsel"));

        let home = cache_root(lookup(&[
            ("XDG_CACHE_HOME", "relative/ignored"),
            ("HOME", "/home/alice"),
        ]))
        .unwrap();
        assert_eq!(home, PathBuf::from("/home/alice/.cache/hirsel"));

        let missing = cache_root(lookup(&[])).err().unwrap();
        assert_eq!(missing.kind(), io::ErrorKind::InvalidInput);
    }
}
