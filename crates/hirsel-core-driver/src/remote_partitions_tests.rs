use super::*;
use crate::remote::Builder;
use crate::remote::build::Executor;
use hirsel_core_net::key_wrap;
use std::fs;
use std::path::{Path, PathBuf};

struct Rig {
    dir: tempfile::TempDir,
}

struct Key {
    path: PathBuf,
    hex: String,
    id: ContentHash,
}

#[derive(Default)]
struct Roles<'a> {
    trusted: &'a [&'a Key],
    checkers: &'a [&'a Key],
    testers: &'a [&'a Key],
    signer: Option<&'a Key>,
    namespace: Option<&'a str>,
}

impl Rig {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn depot(&self) -> PathBuf {
        self.dir.path().join("depot")
    }

    fn key(&self, name: &str) -> Key {
        let pkcs8 = key_wrap::ed25519_generate();
        let path = self.dir.path().join(format!("{name}.pk8"));
        fs::write(&path, &pkcs8).unwrap();
        let public = key_wrap::ed25519_public(&pkcs8).unwrap();
        Key {
            path,
            hex: hirsel_core_ids::hex::encode(&public),
            id: Builder::new(public).id,
        }
    }

    /// A session over the depot whose depot metadata is kept under `cache`:
    /// 256-byte blobs, at most 4096 bytes for one record and its blobs.
    fn session(&self, cache: &str, roles: Roles<'_>) -> Remote {
        let hex = |keys: &[&Key]| keys.iter().map(|k| k.hex.clone()).collect::<Vec<_>>();
        let testers = (roles.testers.iter())
            .map(|k| format!("Tester(key: {:?}, tier: Sentinel)", k.hex))
            .collect::<Vec<_>>()
            .join(", ");
        let signer = roles
            .signer
            .map_or_else(|| "None".into(), |k| format!("Some({:?})", k.path));
        let namespace = roles
            .namespace
            .map_or_else(|| "None".into(), |n| format!("Some({n:?})"));
        let config = hirsel_config_schema::user_config::decode(
            format!(
                "user_v1.Config(routes: [], cache: Some(Remote(url: {url:?}, namespace: {namespace}, \
                 trusted: {trusted:?}, trusted_checkers: {checkers:?}, trusted_testers: [{testers}], \
                 signing_key: {signer}, verdict_epochs: [], settings: Some(RemoteSettings(\
                 record_bytes: Some(4096), blob_bytes: Some(256), work_bytes: Some(4096))))))",
                url = format!("file://{}", self.depot().display()),
                trusted = hex(roles.trusted),
                checkers = hex(roles.checkers),
            )
            .as_bytes(),
        )
        .unwrap()
        .cache
        .unwrap();
        Remote::new(
            config,
            &hirsel_pkg::package_store::Transport::online(),
            Default::default(),
            hirsel_compiler_id::IDENTITY,
            &self.dir.path().join(cache),
        )
        .unwrap()
        .unwrap()
    }

    fn store(&self, name: &str) -> Store {
        Store::cas(&self.dir.path().join(name)).unwrap()
    }

    /// Every file the depot holds, with its bytes.
    fn files(&self) -> BTreeSet<(PathBuf, Vec<u8>)> {
        fn walk(root: &Path, at: &Path, out: &mut BTreeSet<(PathBuf, Vec<u8>)>) {
            let Ok(entries) = fs::read_dir(at) else {
                return;
            };
            for entry in entries {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else if path.file_name().is_some_and(|n| n != ".lock") {
                    let relative = path.strip_prefix(root).unwrap().to_owned();
                    out.insert((relative, fs::read(&path).unwrap()));
                }
            }
        }
        let mut out = BTreeSet::new();
        walk(&self.depot(), &self.depot(), &mut out);
        out
    }
}

fn key(label: &str) -> ContentHash {
    ContentHash::of_bytes(label.as_bytes())
}

/// `len` bytes no other `seed` or offset repeats, 32 at a time.
fn bytes(seed: u8, len: usize) -> Vec<u8> {
    (0..len.div_ceil(32) as u64)
        .flat_map(|block| ContentHash::of_parts("test", [&[seed][..], &block.to_le_bytes()[..]]).0)
        .take(len)
        .collect()
}

fn builder_only<'a>(signer: &'a Key) -> Roles<'a> {
    Roles {
        signer: Some(signer),
        ..Roles::default()
    }
}

fn reading<'a>(trusted: &'a [&'a Key]) -> Roles<'a> {
    Roles {
        trusted,
        ..Roles::default()
    }
}

#[test]
fn a_published_partition_reaches_a_fresh_reader_resting_on_its_builder() {
    let rig = Rig::new();
    let builder = rig.key("builder");
    // Three equal full blobs then a short one: the record repeats a name.
    let repeated = [bytes(1, 256), bytes(1, 256), bytes(1, 256), bytes(2, 10)].concat();
    let (a, empty, exact) = (key("a"), key("empty"), key("exact"));
    rig.session("publisher", builder_only(&builder))
        .publish_partitions(vec![
            (a, repeated.clone()),
            (empty, Vec::new()),
            (exact, bytes(3, 256)),
        ])
        .unwrap();

    let store = rig.store("reader-store");
    let reader = rig.session("reader", reading(&[&builder]));
    assert_eq!(reader.partition(&store, a).unwrap(), Some(repeated.clone()));
    assert_eq!(reader.partition(&store, empty).unwrap(), Some(Vec::new()));
    assert_eq!(
        reader.partition(&store, exact).unwrap(),
        Some(bytes(3, 256))
    );
    assert_eq!(
        reader.partition(&store, key("never published")).unwrap(),
        None
    );
    assert_eq!(reader.basis().builders, BTreeSet::from([builder.id]));

    // With the depot gone only the reader's store can answer, and the result
    // still rests on the builder.
    fs::remove_dir_all(rig.depot()).unwrap();
    let cached = rig.session("reader", reading(&[&builder]));
    assert_eq!(cached.partition(&store, a).unwrap(), Some(repeated));
    assert_eq!(cached.basis().builders, BTreeSet::from([builder.id]));
}

#[test]
fn a_session_that_missed_finds_a_later_batch_only_after_a_refresh_that_reached_the_depot() {
    let rig = Rig::new();
    let builder = rig.key("builder");
    let store = rig.store("reader-store");
    let reader = rig.session("reader", reading(&[&builder]));
    let a = key("a");
    assert_eq!(reader.partition(&store, a).unwrap(), None);

    rig.session("publisher", builder_only(&builder))
        .publish_partitions(vec![(a, bytes(4, 600))])
        .unwrap();
    let catalog = rig
        .files()
        .into_iter()
        .map(|(path, _)| rig.depot().join(path))
        .find(|path| path.starts_with(rig.depot().join("m/c")))
        .unwrap();
    let aside = rig.dir.path().join("catalog");
    fs::rename(&catalog, &aside).unwrap();
    fs::create_dir(&catalog).unwrap();
    assert!(reader.refresh_partitions().is_err());
    assert_eq!(reader.partition(&store, a).unwrap(), None);

    fs::remove_dir(&catalog).unwrap();
    fs::rename(&aside, &catalog).unwrap();
    reader.refresh_partitions().unwrap();
    assert_eq!(reader.partition(&store, a).unwrap(), Some(bytes(4, 600)));
}

#[test]
fn only_a_trusted_builder_publishes_or_grants_a_partition() {
    let rig = Rig::new();
    let (builder, other) = (rig.key("builder"), rig.key("other"));
    let (tester, checker) = (rig.key("tester"), rig.key("checker"));
    let a = key("a");
    rig.session("publisher", builder_only(&builder))
        .publish_partitions(vec![(a, bytes(5, 300))])
        .unwrap();
    let store = rig.store("trusted-store");
    let trusting = rig.session("trusted", reading(&[&builder]));
    assert_eq!(trusting.partition(&store, a).unwrap(), Some(bytes(5, 300)));

    let as_checker = Roles {
        checkers: &[&builder],
        ..Roles::default()
    };
    for (name, roles) in [("checker", as_checker), ("other", reading(&[&other]))] {
        let session = rig.session(name, roles);
        let store = rig.store(&format!("{name}-store"));
        assert_eq!(session.partition(&store, a).unwrap(), None, "{name}");
        assert!(session.basis().is_empty(), "{name}");
    }

    let published = rig.files();
    let refusals = [
        Roles {
            testers: &[&tester],
            signer: Some(&tester),
            ..Roles::default()
        },
        Roles {
            checkers: &[&checker],
            signer: Some(&checker),
            ..Roles::default()
        },
        Roles {
            signer: Some(&builder),
            namespace: Some("pr-1"),
            ..Roles::default()
        },
        Roles {
            trusted: &[&builder],
            ..Roles::default()
        },
    ];
    for (at, roles) in refusals.into_iter().enumerate() {
        let error = rig
            .session(&format!("refused-{at}"), roles)
            .publish_partitions(vec![(key("b"), bytes(6, 300))])
            .unwrap_err();
        assert_eq!(
            error.kind(),
            io::ErrorKind::PermissionDenied,
            "{at}: {error}"
        );
        assert_eq!(rig.files(), published, "{at}");
    }
}

#[test]
fn a_batch_that_cannot_be_published_whole_writes_nothing() {
    let rig = Rig::new();
    let builder = rig.key("builder");
    let publisher = rig.session("publisher", builder_only(&builder));
    let a = key("a");
    // 4097 bytes of blobs exceed the 4096-byte work bound with any record.
    let error = publisher
        .publish_partitions(vec![(a, bytes(7, 300)), (key("b"), bytes(8, 4097))])
        .unwrap_err();
    assert!(error.to_string().contains("work_bytes"), "{error}");
    let error = publisher
        .publish_partitions(vec![(a, bytes(7, 300)), (a, bytes(7, 300))])
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(rig.files(), BTreeSet::new());

    let reader = rig.session("reader", reading(&[&builder]));
    assert_eq!(
        reader.partition(&rig.store("reader-store"), a).unwrap(),
        None
    );
}

#[test]
fn a_batch_retried_after_a_lost_reply_writes_only_what_is_missing() {
    let rig = Rig::new();
    let builder = rig.key("builder");
    let (a, b, c) = (key("a"), key("b"), key("c"));
    let batch = vec![(a, bytes(9, 600)), (b, bytes(10, 30))];
    rig.session("first", builder_only(&builder))
        .publish_partitions(batch.clone())
        .unwrap();
    let published = rig.files();

    let retry = rig.session("retry", builder_only(&builder));
    retry.publish_partitions(batch).unwrap();
    assert_eq!(rig.files(), published);

    retry
        .publish_partitions(vec![(a, bytes(9, 600)), (c, bytes(11, 300))])
        .unwrap();
    let reader = rig.session("reader", reading(&[&builder]));
    let store = rig.store("reader-store");
    assert_eq!(reader.partition(&store, a).unwrap(), Some(bytes(9, 600)));
    assert_eq!(reader.partition(&store, c).unwrap(), Some(bytes(11, 300)));
}

struct Idle;

impl Executor for Idle {
    fn execute(&self, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn an_explicit_build_needs_one_trusted_builder_in_the_main_namespace() {
    let rig = Rig::new();
    let (builder, other) = (rig.key("builder"), rig.key("other"));
    let invalid = [
        Roles {
            trusted: &[&builder, &other],
            ..Roles::default()
        },
        Roles {
            checkers: &[&builder],
            ..Roles::default()
        },
        Roles {
            trusted: &[&builder],
            namespace: Some("pr-1"),
            ..Roles::default()
        },
    ];
    for (at, roles) in invalid.into_iter().enumerate() {
        let session = rig.session(&format!("invalid-{at}"), roles);
        let error = session.set_executor(Arc::new(Idle)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{at}: {error}");
        assert!(session.executor().is_none(), "{at}");
    }
    let session = rig.session("valid", reading(&[&builder]));
    session.set_executor(Arc::new(Idle)).unwrap();
    assert!(session.executor().is_some());
    let error = session.set_executor(Arc::new(Idle)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
}
