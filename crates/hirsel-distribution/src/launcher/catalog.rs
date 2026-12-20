use crate::{
    Channel, Code, Digest, Failure, Locked, ReleaseSource, Result, Tag, fsx,
    host::HOST,
    selection::{Catalog, Lookup, Release, Request, Selector, Winner},
    startup::Authorization,
    statements::{ENVELOPE_LIMIT, Record, Trust},
};
use rustix::fd::OwnedFd;
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const FIRST_INLINE_RELEASE: &str = include_str!("../../../../docs/spec/inline-toolchain-floor");

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Checkpoint {
    sequence: u64,
    expires: u64,
    envelope: Digest,
}

#[derive(Deserialize, Serialize)]
struct Pointer {
    checkpoint: Checkpoint,
    envelope: String,
}

struct Store<'a> {
    state: Option<&'a OwnedFd>,
    home: &'a Path,
    read_only: bool,
}

impl Store<'_> {
    fn read<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        self.state
            .map(|dir| fsx::read_record(dir, key))
            .transpose()
            .map(Option::flatten)
    }
}

impl Catalog for Store<'_> {
    fn open(&self, lookup: Lookup<'_>) -> Result<Option<Box<dyn Read + '_>>> {
        let digest = match lookup {
            Lookup::Authorization => {
                return Err(Failure::integrity(
                    "authorization requires its durable checkpoint",
                ));
            }
            Lookup::Tag(tag) => match self.read(&tag_key(tag))? {
                Some(digest) => digest,
                None => return Ok(None),
            },
            Lookup::Record(digest) => digest,
            Lookup::Pointer(name) => {
                let p: Option<Pointer> = self.read(&pointer_key(name))?;
                return Ok(p.map(|p| Box::new(std::io::Cursor::new(p.envelope)) as Box<dyn Read>));
            }
        };
        let Some(dir) = self.state else {
            return Ok(None);
        };
        Ok(fsx::open_owned_file(dir, &format!("record-{digest}.json"))?
            .map(|f| Box::new(f) as Box<dyn Read>))
    }
}

fn tag_key(tag: &Tag) -> String {
    format!("tag-{}.json", Digest::of(tag.canonical().as_bytes()))
}
fn pointer_key(name: &str) -> String {
    format!("pointer-{}.json", Digest::of(name.as_bytes()))
}

impl Store<'_> {
    fn tag_for_record(&self, digest: Digest) -> Result<Option<Tag>> {
        self.read(&format!("record-{digest}.tag"))
    }
    fn checkpoint(&self, name: &str) -> Result<Option<Checkpoint>> {
        Ok(self
            .read::<Pointer>(&pointer_key(name))?
            .map(|p| p.checkpoint))
    }
    fn advance(
        &self,
        name: &str,
        previous: Option<Checkpoint>,
        new: Checkpoint,
        bytes: &[u8],
        release: &Release,
    ) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        let locked = super::lock(self.home, true)?.expect("created prefix");
        let key = pointer_key(name);
        let existing = fsx::read_record::<Pointer>(locked.state(), &key)?.map(|p| p.checkpoint);
        if existing == Some(new) {
            return Ok(());
        }
        if existing != previous {
            return Err(Failure::new(
                Code::Busy,
                "release pointer changed during resolution",
            ));
        }
        remember(&locked, &release.tag, release.record, &release.envelope)?;
        fsx::write_record(
            locked.state(),
            &key,
            &Pointer {
                checkpoint: new,
                envelope: std::str::from_utf8(bytes)
                    .map_err(|_| Failure::integrity("invalid release pointer encoding"))?
                    .into(),
            },
        )
    }
}

fn read_statement(catalog: &dyn Catalog, key: Lookup<'_>) -> Result<Option<Vec<u8>>> {
    let Some(stream) = catalog.open(key)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    stream
        .take(ENVELOPE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Failure::filesystem("read toolchain statement", e))?;
    if bytes.len() > ENVELOPE_LIMIT {
        return Err(Failure::integrity("oversize release envelope"));
    }
    Ok(Some(bytes))
}

fn published<'a>(key: &Lookup<'a>) -> (String, Option<&'a str>) {
    match key {
        Lookup::Pointer(name @ ("pre" | "stable" | "latest")) => ("channels".into(), Some(name)),
        Lookup::Authorization => ("keys".into(), None),
        Lookup::Record(d) => (format!("records/{d}"), None),
        Lookup::Tag(t) => (format!("tags/{}", t.canonical()), None),
        Lookup::Pointer(name @ ("canary" | "nightly")) => (format!("rolling/{name}"), None),
        Lookup::Pointer(name) => match name.strip_prefix("commit:") {
            Some(commit) => (format!("commits/{commit}"), None),
            None => (format!("series/{name}"), None),
        },
    }
}

fn limit(slot: Option<&str>) -> u64 {
    match slot {
        Some(_) => 3 * ENVELOPE_LIMIT as u64 + 1024,
        None => ENVELOPE_LIMIT as u64,
    }
}

fn statement(bytes: Vec<u8>, slot: Option<&str>) -> Result<Option<Box<dyn Read>>> {
    let bytes = match slot {
        Some(name) => crate::statements::channel_envelope(&bytes, name)?,
        None => Some(bytes),
    };
    Ok(bytes.map(|b| Box::new(std::io::Cursor::new(b)) as Box<dyn Read>))
}

impl Catalog for ReleaseSource {
    fn open(&self, key: Lookup<'_>) -> Result<Option<Box<dyn Read + '_>>> {
        let (path, slot) = published(&key);
        let url = format!(
            "https://hirsel.ai/releases/v2/{}.json",
            path.replace('+', "%2B")
        );
        match self.get(&url, &path) {
            Ok((body, len)) => statement(
                crate::transport::metadata(body, len, limit(slot), &path)?,
                slot,
            ),
            Err(error) if error.code == Code::ReleaseMissing => Ok(None),
            Err(error) => Err(error),
        }
    }
}

pub struct Mirror(PathBuf);

impl Mirror {
    pub fn new(directory: &Path) -> Result<Self> {
        if !directory.is_dir() {
            return Err(Failure::input(
                "catalog",
                format!("{} is not a directory", directory.display()),
            ));
        }
        Ok(Self(directory.to_owned()))
    }
}

impl Catalog for Mirror {
    fn open(&self, key: Lookup<'_>) -> Result<Option<Box<dyn Read + '_>>> {
        let (path, slot) = published(&key);
        let file = match std::fs::File::open(self.0.join(format!("{path}.json"))) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Failure::filesystem("open catalog statement", e)),
        };
        let mut bytes = Vec::new();
        file.take(limit(slot) + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| Failure::filesystem("read catalog statement", e))?;
        if bytes.len() as u64 > limit(slot) {
            return Err(Failure::integrity(format!("{path} exceeds its size limit")));
        }
        statement(bytes, slot)
    }
}

fn cached_record(dir: &OwnedFd, tag: &Tag, digest: Digest) -> Result<Record> {
    let path = format!("record-{digest}.json");
    let file = fsx::open_owned_file(dir, &path)?
        .ok_or_else(|| Failure::integrity(format!("missing cached release record {digest}")))?;
    let mut bytes = Vec::new();
    file.take(ENVELOPE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Failure::filesystem("read cached release record", error))?;
    Record::cached(&bytes, tag, digest)
}

pub(super) fn same_cached_release(
    dir: &OwnedFd,
    tag: &Tag,
    first: Digest,
    other: Digest,
) -> Result<bool> {
    if first == other {
        return Ok(true);
    }
    let previous: Option<Tag> = fsx::read_record(dir, &format!("record-{other}.tag"))?;
    if previous.as_ref() != Some(tag) {
        return Ok(false);
    }
    let first = cached_record(dir, tag, first)?;
    let other = cached_record(dir, tag, other)?;
    Ok(first.appends(&other) || other.appends(&first))
}

pub(super) fn same_release(dir: &OwnedFd, release: &Release, digest: Digest) -> Result<bool> {
    if release.record == digest {
        return Ok(true);
    }
    let previous: Option<Tag> = fsx::read_record(dir, &format!("record-{digest}.tag"))?;
    if previous.as_ref() != Some(&release.tag) {
        return Ok(false);
    }
    let before = cached_record(dir, &release.tag, digest)?;
    let candidate = Record::cached(&release.envelope, &release.tag, release.record)?;
    Ok(candidate.appends(&before) || before.appends(&candidate))
}

pub(super) fn remember(locked: &Locked, tag: &Tag, digest: Digest, bytes: &[u8]) -> Result<()> {
    let dir = locked.state();
    let key = tag_key(tag);
    let mut select = true;
    if let Some(prior) = fsx::read_record::<Digest>(dir, &key)?
        && prior != digest
    {
        let before = cached_record(dir, tag, prior)?;
        let candidate = Record::cached(bytes, tag, digest)?;
        select = candidate.appends(&before);
        if !select && !before.appends(&candidate) {
            return Err(Failure::integrity(format!(
                "signed record replaced published hosts for {}",
                tag.canonical()
            )));
        }
    }
    fsx::write_bytes(dir, &format!("record-{digest}.json"), bytes, 0o600)?;
    fsx::write_record(dir, &format!("record-{digest}.tag"), tag)?;
    if select {
        fsx::write_record(dir, &key, &digest)?;
    }
    Ok(())
}

pub(super) fn check_pin_floor(tag: &Tag) -> Result<()> {
    let first: Tag = FIRST_INLINE_RELEASE.trim().parse()?;
    if tag.cmp_precedence(&first).is_lt() {
        return Err(Failure::new(
            Code::UnsupportedInlineToolchain,
            format!(
                "{} predates inline toolchain pins; select {} or later",
                tag.canonical(),
                first.canonical()
            ),
        ));
    }
    Ok(())
}

pub(super) enum Selection<'a> {
    Project(&'a Winner),
    Bootstrap(&'a Channel),
    Inspect(&'a Channel),
}

fn trust(store: &Store<'_>, authority: &super::Authority<'_>, refresh: bool) -> Result<Trust> {
    let embedded = Trust::update(authority.root, authority.grants, 0)?;
    let saved = store.read::<Authorization>("release-keys.json")?;
    let current = if let Some(saved) = &saved {
        let saved = Trust::cached(
            authority.root,
            saved.envelope.as_bytes(),
            saved.sequence,
            saved.digest,
        )?;
        if saved.sequence > embedded.sequence {
            saved
        } else {
            if saved.sequence == embedded.sequence
                && saved.payload_digest != embedded.payload_digest
            {
                return Err(Failure::integrity(
                    "release authorization changed at the same sequence",
                ));
            }
            embedded
        }
    } else {
        embedded
    };
    if !refresh {
        return Ok(current);
    }
    let bytes = read_statement(authority.catalog, Lookup::Authorization)?.ok_or_else(|| {
        Failure::new(Code::ReleaseMissing, "release key authorization is missing")
    })?;
    let incoming = Trust::update(authority.root, &bytes, 0)?;
    if incoming.sequence == current.sequence && incoming.payload_digest == current.payload_digest {
        return Ok(current);
    }
    if incoming.sequence <= current.sequence {
        return Err(Failure::integrity("replayed release key authorization"));
    }
    if store.read_only {
        return Ok(incoming);
    }
    let locked = super::lock(store.home, true)?.expect("created manager home");
    let prior = fsx::read_record::<Authorization>(locked.state(), "release-keys.json")?;
    if prior.as_ref().map(|p| (p.sequence, p.digest))
        != saved.as_ref().map(|p| (p.sequence, p.digest))
    {
        return Err(Failure::new(
            Code::Busy,
            "release authorization changed during resolution",
        ));
    }
    fsx::write_record(
        locked.state(),
        "release-keys.json",
        &Authorization {
            sequence: incoming.sequence,
            digest: incoming.payload_digest,
            envelope: String::from_utf8(bytes)
                .map_err(|_| Failure::integrity("invalid release authorization"))?,
        },
    )?;
    Ok(incoming)
}

pub(super) fn resolve(
    home: &Path,
    selection: Selection<'_>,
    authority: &super::Authority<'_>,
    offline: bool,
    state: Option<&OwnedFd>,
    targets: &[String],
) -> Result<Release> {
    let store = Store {
        state,
        home,
        read_only: matches!(selection, Selection::Inspect(_)),
    };
    if let Selection::Project(Winner {
        request: Request::Pinned(pin),
        ..
    }) = &selection
    {
        check_pin_floor(&pin.release)?;
    }
    let refresh = !offline
        && match &selection {
            Selection::Project(Winner {
                request: Request::Pinned(pin),
                ..
            }) => store.open(Lookup::Record(pin.record))?.is_none(),
            Selection::Project(Winner {
                request: Request::Published(Selector::Exact(tag)),
                ..
            })
            | Selection::Bootstrap(Channel::Exact(tag))
            | Selection::Inspect(Channel::Exact(tag)) => store.open(Lookup::Tag(tag))?.is_none(),
            Selection::Project(Winner {
                request: Request::Record(_) | Request::Local { .. },
                ..
            }) => false,
            _ => true,
        };
    let trust = trust(&store, authority, refresh)?;
    let resolver = Resolver {
        store: &store,
        remote: authority.catalog,
        trust: &trust,
        now: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::integrity("system clock predates release epoch"))?
            .as_secs(),
    };
    match selection {
        Selection::Project(winner) => resolver.resolve(winner, offline, targets),
        Selection::Bootstrap(channel) | Selection::Inspect(channel) => {
            resolver.bootstrap(channel, offline, targets)
        }
    }
}

pub(super) fn recheck(
    locked: &Locked,
    authority: &super::Authority<'_>,
    release: &Release,
) -> Result<()> {
    let store = Store {
        home: locked.prefix(),
        state: Some(locked.state()),
        read_only: true,
    };
    trust(&store, authority, false)?.record(
        &release.envelope,
        &release.tag,
        Some(release.record),
    )?;
    Ok(())
}

struct Resolver<'a> {
    store: &'a Store<'a>,
    remote: &'a dyn Catalog,
    trust: &'a Trust,
    now: u64,
}

impl Resolver<'_> {
    fn resolve(&self, winner: &Winner, offline: bool, targets: &[String]) -> Result<Release> {
        self.request(&winner.request, offline, targets)
            .map_err(|mut e| {
                e.detail = format!("{:?}: {}", winner.source, e.detail);
                e
            })
    }

    fn bootstrap(&self, channel: &Channel, offline: bool, targets: &[String]) -> Result<Release> {
        let pointer = |name| {
            let found = self.pointer(name, offline, targets)?;
            if found.is_none() && self.store.checkpoint(name)?.is_some() {
                return Err(self.missing(name, offline));
            }
            Ok(found)
        };
        let found = match channel {
            Channel::Exact(tag) => return self.exact(tag, None, offline, targets, None),
            Channel::Default => match pointer("stable")? {
                Some(stable) => Some(stable),
                None => pointer("latest")?,
            },
            _ => pointer(channel.name())?,
        };
        found.ok_or_else(|| self.missing(channel.name(), offline))
    }

    fn request(&self, request: &Request, offline: bool, targets: &[String]) -> Result<Release> {
        match request {
            Request::Local { .. } => {
                Err(Failure::input("toolchain", "expected a published release"))
            }
            Request::Pinned(pin) => self.exact(
                &pin.release,
                Some(pin.record),
                offline,
                targets,
                Some(&pin.request),
            ),
            Request::Record(d) => {
                let tag = self
                    .store
                    .tag_for_record(*d)?
                    .ok_or_else(|| self.missing(&format!("record:{d}"), true))?;
                self.exact(&tag, Some(*d), true, targets, None)
            }
            Request::Published(Selector::Exact(tag)) => {
                self.exact(tag, None, offline, targets, None)
            }
            Request::Published(selector) => {
                let name = selector.to_string();
                self.pointer(&name, offline, targets)?
                    .ok_or_else(|| self.missing(&name, offline))
            }
        }
    }

    fn pointer(&self, name: &str, offline: bool, targets: &[String]) -> Result<Option<Release>> {
        let previous = self.store.checkpoint(name)?;
        let cached = offline || previous.is_some_and(|p| self.now < p.expires);
        let source: &dyn Catalog = if cached { self.store } else { self.remote };
        let Some(bytes) = read_statement(source, Lookup::Pointer(name))? else {
            return Ok(None);
        };
        // An exact replay of the committed envelope reopens that decision.
        // Any new envelope must advance the persisted per-selector sequence.
        let envelope = Digest::of(&bytes);
        let prior = previous.map_or(0, |p| {
            if cached && p.envelope == envelope {
                p.sequence.saturating_sub(1)
            } else {
                p.sequence
            }
        });
        let pointer = self.trust.pointer(&bytes, name, self.now, prior)?;
        let new = Checkpoint {
            sequence: pointer.sequence,
            expires: pointer.expires,
            envelope,
        };
        if cached && previous != Some(new) {
            return Err(Failure::integrity(
                "cached pointer differs from local checkpoint",
            ));
        }
        let record = self.bytes(&pointer.tag, Some(pointer.record_sha256), offline)?;
        let release = self.host_release(
            pointer.record(self.trust, &record)?,
            pointer.record_sha256,
            targets,
            record,
        )?;
        if previous != Some(new) {
            self.store.advance(name, previous, new, &bytes, &release)?;
        }
        Ok(Some(release))
    }

    fn bytes(&self, tag: &Tag, digest: Option<Digest>, offline: bool) -> Result<Vec<u8>> {
        let key = digest.map_or(Lookup::Tag(tag), Lookup::Record);
        if let Some(bytes) = read_statement(self.store, key.clone())? {
            return Ok(bytes);
        }
        if !offline && let Some(bytes) = read_statement(self.remote, key)? {
            return Ok(bytes);
        }
        Err(self.missing(&tag.canonical(), offline))
    }

    fn missing(&self, name: &str, offline: bool) -> Failure {
        let location = if offline {
            "verified local store"
        } else {
            "release catalog"
        };
        Failure::new(
            Code::ReleaseMissing,
            format!(
                "{name} is unavailable for {} in the {location}; use hirsel toolchain install {name}",
                HOST
            ),
        )
    }

    fn exact(
        &self,
        tag: &Tag,
        digest: Option<Digest>,
        offline: bool,
        targets: &[String],
        selector: Option<&Selector>,
    ) -> Result<Release> {
        let bytes = self.bytes(tag, digest, offline)?;
        let (record, digest) = self.trust.record(&bytes, tag, digest)?;
        if selector.is_some_and(|s| !s.matches(&record.tag, &record.commit)) {
            return Err(Failure::integrity(
                "release record differs from the pinned request",
            ));
        }
        self.host_release(record, digest, targets, bytes)
    }

    fn host_release(
        &self,
        record: Record,
        digest: Digest,
        targets: &[String],
        envelope: Vec<u8>,
    ) -> Result<Release> {
        let tag = record.tag.canonical();
        let row = record
            .hosts
            .into_iter()
            .find(|h| h.host == HOST)
            .ok_or_else(|| {
                Failure::new(
                    Code::UnsupportedHost,
                    format!("host absent: {tag} has no archive for {}", HOST),
                )
            })?;
        for target in targets {
            if !row.targets.contains(target) {
                return Err(Failure::input(
                    "targets",
                    format!(
                        "{tag} on {} lacks {target}; available targets: {}",
                        HOST,
                        row.targets.join(", ")
                    ),
                ));
            }
        }
        let root = self
            .store
            .home
            .join("toolchains")
            .join(tag)
            .join(&row.host)
            .join(row.sha256.to_string());
        Ok(Release {
            tag: record.tag,
            commit: record.commit,
            record: digest,
            host: row.host,
            targets: row.targets,
            archive: row.sha256,
            size: row.size,
            root,
            envelope,
            launcher_asset: row
                .assets
                .into_iter()
                .find(|a| a.role == crate::statements::AssetRole::Launcher)
                .map(|a| (a.name, a.sha256)),
        })
    }
}
