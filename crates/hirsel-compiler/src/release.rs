//! The release a `hirsel` runs as: the version stamped into it after linking,
//! checked against its installation's build record, or a local build.
use crate::host::installed_toolchain_root;
use hirsel_config_schema::install_layout::BUILD_RECORD;
use hirsel_core_ids::hirsel_version::HirselVersion;
use std::io;
use std::path::Path;

// tools/toolchain-dist stamps this record after linking and optimization.
#[repr(C)]
struct ReleaseStamp {
    marker: [u8; 16],
    version: [u8; 128],
}

#[used]
static RELEASE_STAMP: ReleaseStamp = ReleaseStamp {
    marker: *b"HIRSEL-REL-TAG\0\x01",
    version: [0; 128],
};

fn embedded_version() -> io::Result<Option<HirselVersion>> {
    // SAFETY: the record is initialized, aligned, and never written in the
    // running process. A volatile load observes the packaged bytes even
    // with link-time optimization.
    let stamp = unsafe { std::ptr::read_volatile(&raw const RELEASE_STAMP) };
    parse_release_stamp(&stamp.version)
}

fn parse_release_stamp(bytes: &[u8; 128]) -> io::Result<Option<HirselVersion>> {
    let invalid = || io::Error::other("invalid embedded Hirsel release version");
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or_else(invalid)?;
    if bytes[end..].iter().any(|byte| *byte != 0) {
        return Err(invalid());
    }
    if end == 0 {
        return Ok(None);
    }
    let text = std::str::from_utf8(&bytes[..end]).map_err(|_| invalid())?;
    HirselVersion::from_release(Some(text))
        .filter(|version| version.as_str() == text)
        .map(Some)
        .ok_or_else(invalid)
}

/// The release the build record of the toolchain `root` stamps.
fn build_record_version(root: &Path) -> io::Result<HirselVersion> {
    #[derive(serde::Deserialize)]
    struct Stamp {
        version: String,
    }
    let path = root.join(BUILD_RECORD);
    let bytes = std::fs::read(&path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let invalid = || {
        io::Error::other(format!(
            "{} does not stamp a version MAJOR.MINOR.PATCH[-PRE][+BUILD]",
            path.display()
        ))
    };
    let stamp: Stamp = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    HirselVersion::from_release(Some(&stamp.version))
        .filter(|version| version.as_str() == stamp.version)
        .ok_or_else(invalid)
}

/// The release of the toolchain `root`: its build record's, or a local build
/// when it has none.
fn build_version(root: &Path) -> io::Result<HirselVersion> {
    match build_record_version(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(local()),
        version => version,
    }
}

fn local() -> HirselVersion {
    HirselVersion::from_release(None).expect("0.0.0-dev is a version")
}

/// The release the `hirsel` at `compiler`, this executable, runs as.
pub fn compiler_version(compiler: &Path) -> io::Result<HirselVersion> {
    version_at(compiler, embedded_version()?)
}

fn version_at(compiler: &Path, embedded: Option<HirselVersion>) -> io::Result<HirselVersion> {
    let Some(root) = installed_toolchain_root(compiler)? else {
        return Ok(embedded.unwrap_or_else(local));
    };
    let Some(embedded) = embedded else {
        return build_version(&root);
    };
    let record = build_record_version(&root)?;
    if embedded != record {
        return Err(io::Error::other(format!(
            "embedded Hirsel version {embedded} differs from {} version {record}",
            root.join(BUILD_RECORD).display()
        )));
    }
    Ok(record)
}

#[cfg(test)]
#[test]
fn embedded_release_version_requires_canonical_bytes() {
    fn slot(bytes: &[u8]) -> [u8; 128] {
        let mut slot = [0; 128];
        slot[..bytes.len()].copy_from_slice(bytes);
        slot
    }

    assert_eq!(parse_release_stamp(&[0; 128]).unwrap(), None);
    assert_eq!(
        parse_release_stamp(&slot(b"0.4.4-pre+test.1"))
            .unwrap()
            .unwrap()
            .as_str(),
        "0.4.4-pre+test.1"
    );
    for malformed in [
        b"v0.4.4".as_slice(),
        b" 0.4.4",
        b"0.4.4\0x",
        b"\0x",
        b"\xff",
        &[b'x'; 128],
    ] {
        assert!(parse_release_stamp(&slot(malformed)).is_err());
    }
}

#[cfg(test)]
#[test]
fn registered_dev_stamp_requires_a_build_record() {
    let root = tempfile::tempdir().unwrap();
    let dev = HirselVersion::from_release(None).unwrap();
    assert_eq!(
        version_at(&root.path().join("hirsel"), Some(dev.clone())).unwrap(),
        dev
    );

    std::fs::write(root.path().join("hirsel-core-toolchain.json"), "{}").unwrap();
    assert_eq!(version_at(&root.path().join("hirsel"), None).unwrap(), dev);
    assert_eq!(
        version_at(&root.path().join("hirsel"), Some(dev.clone()))
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotFound
    );

    std::fs::write(root.path().join(BUILD_RECORD), r#"{"version":"0.0.0-dev"}"#).unwrap();
    assert_eq!(
        version_at(&root.path().join("hirsel"), Some(dev))
            .unwrap()
            .as_str(),
        "0.0.0-dev"
    );
}
