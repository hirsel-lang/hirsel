use super::{ArchiveLimits, Digest, MemberKind, Verified};
use crate::Code;
use flate2::{Compression, write::GzEncoder};
use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{Cursor, Write},
    os::unix::fs::PermissionsExt,
};
use tar::{Builder, EntryType, Header};

fn archive(define: impl FnOnce(&mut Builder<GzEncoder<Vec<u8>>>)) -> Vec<u8> {
    let mut builder = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    define(&mut builder);
    builder.into_inner().unwrap().finish().unwrap()
}

fn member(
    builder: &mut Builder<GzEncoder<Vec<u8>>>,
    path: &[u8],
    kind: EntryType,
    link: Option<&str>,
    data: &[u8],
) {
    let mut header = Header::new_gnu();
    header.as_mut_bytes()[..path.len()].copy_from_slice(path);
    header.set_mode(0o6755);
    header.set_entry_type(kind);
    header.set_size(data.len() as u64);
    if let Some(link) = link {
        header.set_link_name(link).unwrap();
    }
    header.set_cksum();
    builder.append(&header, data).unwrap();
}

#[test]
fn archive_admission() {
    let allowed = archive(|builder| {
        member(builder, b"./", EntryType::Directory, None, b"");
        member(
            builder,
            b"./libexec/hirsel/darwin-foreign/darwin-cc",
            EntryType::Regular,
            None,
            b"synthetic darwin-cc",
        );
        member(
            builder,
            b"libexec/hirsel/darwin-foreign/",
            EntryType::Directory,
            None,
            b"",
        );
        member(
            builder,
            b"libexec/hirsel/darwin-foreign/darwin-cxx",
            EntryType::Symlink,
            Some("darwin-cc"),
            b"",
        );
        member(
            builder,
            b"bin/tool",
            EntryType::Symlink,
            Some("../libexec/hirsel/darwin-foreign/darwin-cc"),
            b"",
        );
        let long_path = format!("long/{}", "x".repeat(110));
        let mut header = Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o555);
        builder
            .append_data(&mut header, &long_path, Cursor::new(b"x"))
            .unwrap();
        builder
            .append_pax_extensions([("path", b"pax/long-file".as_slice())])
            .unwrap();
        member(builder, b"fallback", EntryType::Regular, None, b"pax");
    });
    let root = tempfile::tempdir().unwrap();
    let parent = File::open(root.path()).unwrap();
    let limits = ArchiveLimits::default();
    let admit = |name: &str, data: &[u8], digest: Digest, cap| {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(data).unwrap();
        Verified::new(&mut file, digest, cap)?.extract(&parent, OsStr::new(name))
    };
    let reject = |name: &str, data: &[u8], cap, reason: &str| {
        let error = admit(name, data, Digest::of(data), cap).unwrap_err();
        assert_eq!(error.code, Code::IntegrityFailure, "{name}: {error:?}");
        assert!(error.detail.contains(reason), "{name}: {error:?}");
        assert!(!root.path().join(name).exists());
        assert!(!root.path().join("outside").exists());
    };
    let bad = admit("uncreated", &allowed, Digest::of(b"tampered"), limits).unwrap_err();
    assert_eq!(bad.code, Code::IntegrityFailure);
    assert!(!root.path().join("uncreated").exists());
    let inventory = admit("stage", &allowed, Digest::of(&allowed), limits).unwrap();
    let stage = root.path().join("stage");
    let kit = stage.join("libexec/hirsel/darwin-foreign");
    assert_eq!(
        fs::read_link(kit.join("darwin-cxx")).unwrap(),
        std::path::Path::new("darwin-cc")
    );
    assert_eq!(
        fs::read(stage.join("bin/tool")).unwrap(),
        b"synthetic darwin-cc"
    );
    assert_eq!(
        fs::read(kit.join("darwin-cxx")).unwrap(),
        b"synthetic darwin-cc"
    );
    assert_eq!(fs::read(stage.join("pax/long-file")).unwrap(), b"pax");
    let long = stage.join("long").join("x".repeat(110));
    assert_eq!(fs::read(&long).unwrap(), b"x");
    let mode = |path: &std::path::Path| path.metadata().unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode(&long), 0o555);
    assert_eq!(mode(&kit.join("darwin-cc")), 0o755);
    assert!(inventory.iter().any(|member| matches!(member.kind,
        MemberKind::File { executable: 0o111, sha256, .. } if sha256 == Digest::of(b"synthetic darwin-cc"))));

    let compressed = allowed.len() as u64 - 1;
    reject(
        "compressed",
        &allowed,
        ArchiveLimits {
            compressed,
            ..limits
        },
        "compressed archive",
    );
    reject(
        "expanded",
        &allowed,
        ArchiveLimits {
            expanded: 511,
            ..limits
        },
        "expanded archive",
    );
    reject(
        "member",
        &allowed,
        ArchiveLimits {
            member: 1,
            ..limits
        },
        "member exceeds",
    );
    let single = ArchiveLimits {
        members: 1,
        ..limits
    };
    reject("count", &allowed, single, "member count");
    let rooted = archive(|b| {
        member(b, b"./", EntryType::Directory, None, b"");
        member(b, b"real", EntryType::Regular, None, b"x");
    });
    reject("root-count", &rooted, single, "member count");

    for (name, path, reason) in [
        ("depth", "d/".repeat(128) + "f", "depth limit"),
        ("component", "f".repeat(256), "path exceeds its byte limit"),
        (
            "headers",
            "a".repeat(1 << 20),
            "headers exceed their byte limit",
        ),
    ] {
        let bytes = archive(|builder| {
            member(builder, b"real", EntryType::Regular, None, b"fixture");
            builder
                .append_pax_extensions([("path", path.as_bytes())])
                .unwrap();
            member(builder, b"fallback", EntryType::Regular, None, b"");
        });
        reject(name, &bytes, limits, reason);
    }

    use EntryType::{Directory, Link, Regular, Symlink};
    for (name, path, kind, target) in [
        ("traversal", &b"../outside"[..], Regular, None),
        ("absolute", b"/outside", Regular, None),
        ("non-utf8", b"dir/\xff", Regular, None),
        ("reserved", b"./install-receipt.json", Regular, None),
        ("hardlink", b"alias", Link, Some("real")),
        ("external-link", b"alias", Symlink, Some("../outside")),
        ("dangling", b"alias", Symlink, Some("missing")),
        ("symlink-directory", b"alias", Symlink, Some("dir")),
        ("duplicate", b"./real", Regular, None),
    ] {
        let bytes = archive(|b| {
            member(b, b"real", Regular, None, b"fixture");
            member(b, b"dir", Directory, None, b"");
            member(b, path, kind, target, b"");
        });
        reject(name, &bytes, limits, "");
    }

    let collision = archive(|b| {
        member(b, b"alias", Symlink, Some("regular"), b"");
        member(
            b,
            b"alias/file",
            Regular,
            None,
            b"never write through a link",
        );
        member(b, b"regular", Regular, None, b"fixture");
    });
    reject("collision", &collision, limits, "");
    reject("truncated", &allowed[..allowed.len() - 4], limits, "");
    assert_eq!(
        fs::read(stage.join("bin/tool")).unwrap(),
        b"synthetic darwin-cc"
    );
}
