//! A word that arrives in a replaying unit inside a value, a helper's entry,
//! its result or an item, made from its recorded part (docs/recording.md,
//! "Handle snapshots"). It takes the receiving unit's next object ordinal, as
//! the recorder numbered it there. A `Secret` or `KeyShare` arrives with no
//! bytes and no charge, as do the other media handles: replay takes their
//! key-dependent operations from the tape. A `KeyShare` back in the unit that
//! paid it holds that unit's charge again. A
//! granted capability arrives as a grant of the receiving unit's registry on
//! its own cell, so its operations are that unit's.
use super::super::super::*;
use super::Unpacked;
use hirsel_core_ids::launch::GrantKind;
use hirsel_core_layout::cross::{
    CAPABILITY, CLIENT, FUNCTION, MEDIA, POSTED_PUBLISHER, POSTED_READER, SECRET, SHARED, SOCKET,
};
use hirsel_core_net::{SecretPolicy, key_agreement::Group};
use hirsel_rt_host::host_file::{Registry, RunGrants};
use hirsel_rt_host::secret::{Made, Origin};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Where a value arrives: the receiving unit's registry, if it has host
/// files, and the cell and generation of its tape.
#[derive(Clone, Copy)]
pub(in crate::tape) struct Receiver<'a> {
    pub(in crate::tape) registry: Option<&'a Registry>,
    pub(in crate::tape) stream: u32,
    pub(in crate::tape) provider: Provider,
    pub(in crate::tape) generation: u32,
    pub(in crate::tape) blobs: &'a blobs::BlobStore,
    pub(in crate::tape) run_config: *const hirsel_rt_kernel::process::Config,
}

/// Where receiver object ordinals come from while unpacking a value: inline
/// from the `Value` stream, or from the enclosing `Shared` snapshot's
/// `nested_ords` when unpacking a `CanonicalValue` from `BLOB_STREAM`.
enum OrdinalSource<'a> {
    Inline,
    Nested(&'a mut std::vec::IntoIter<u64>),
}

impl OrdinalSource<'_> {
    fn read(&mut self, c: &mut format::Cursor<'_>) -> Result<u64, Unpacked> {
        match self {
            Self::Inline => Ok(c.varint()?),
            Self::Nested(iter) => iter.next().ok_or(Unpacked::Layout),
        }
    }
}

/// The word of one owner part of `kind`, read from `c`: a function's code
/// word, a granted capability's new grant, a `Secret`'s new designation in
/// the run's secrets, or an arriving media handle with no key.
pub(in crate::tape) fn word(
    live: &mut Live,
    at: Receiver<'_>,
    kind: u64,
    c: &mut format::Cursor<'_>,
) -> Result<u64, Unpacked> {
    let mut stack = Vec::new();
    word_with(live, at, kind, c, OrdinalSource::Inline, &mut stack)
}

fn word_with(
    live: &mut Live,
    at: Receiver<'_>,
    kind: u64,
    c: &mut format::Cursor<'_>,
    mut source: OrdinalSource<'_>,
    stack: &mut Vec<[u8; 32]>,
) -> Result<u64, Unpacked> {
    let grants = at.registry.map(Registry::run_grants);
    match (kind, c.u8()?) {
        (FUNCTION, 2) => {
            let identity = c.bytes()?;
            run::identities::code_of(identity).ok_or(Unpacked::MissingCode)
        }
        (SECRET, 1) => {
            if c.u8()? != 7 || source.read(c)? != live.unit_object() {
                return Err(Unpacked::Layout);
            }
            let made = c.u8()?;
            let stream = c.u32()?;
            let ordinal = c.varint()?;
            let made = match made {
                0 => Made::Granted(ordinal),
                1 => Made::Sealed(ordinal),
                4 => Made::Fetched(ordinal),
                5 => Made::GeneratedSigningKey(ordinal),
                6 => Made::Prompted(ordinal),
                7 => Made::Agreed(ordinal),
                8 => Made::KemShared(ordinal),
                // Whether the program held a derived or unwrapped secret's
                // bytes follows its parent's, which the designation omits.
                2 | 3 => return Err(Unpacked::Unsupported(DERIVED)),
                _ => return Err(Unpacked::Layout),
            };
            let policy = std::str::from_utf8(c.bytes()?)
                .ok()
                .and_then(SecretPolicy::parse)
                .ok_or(Unpacked::Layout)?;
            let grants = grants.ok_or(Unpacked::Unsupported(NO_FILES))?;
            Ok(grants
                .secrets()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .arrived(Origin { made, stream }, policy))
        }
        (CAPABILITY, 1) => capability(live, at, c, &mut source),
        (MEDIA, 1) if matches!(source, OrdinalSource::Inline) => media(live, at.stream, grants, c),
        (CLIENT, 1) if matches!(source, OrdinalSource::Inline) => client(live, c),
        (SHARED, 1) => shared_with(live, at, c, source, stack),
        (SOCKET, 1) if matches!(source, OrdinalSource::Inline) => socket(live, c),
        (POSTED_PUBLISHER, 1) if matches!(source, OrdinalSource::Inline) => {
            posted_handle(live, c, true)
        }
        (POSTED_READER, 1) if matches!(source, OrdinalSource::Inline) => {
            posted_handle(live, c, false)
        }
        _ => Err(Unpacked::Layout),
    }
}

/// A capability from its snapshot after the tag (recording.md, "Snapshots"):
/// tag 5, its ordinal where it arrives, its kind and stored bytes. It is
/// granted on the receiving unit's cell, which keeps its grant so a value
/// that carries it on snapshots it again.
fn capability(
    live: &mut Live,
    at: Receiver<'_>,
    c: &mut format::Cursor<'_>,
    source: &mut OrdinalSource<'_>,
) -> Result<u64, Unpacked> {
    match c.u8()? {
        5 => {}
        6 => return Err(Unpacked::Unsupported(VIRTUAL)),
        format::HOMED_CAPABILITY => return virtual_clock(live, at, c, source),
        format::SERVED_DIR_CAPABILITY => return served_dir(live, at, c, source),
        format::MARKER_CAPABILITY => return marker_capability(live, at, c, source),
        _ => return Err(Unpacked::Layout),
    }
    let ordinal = source.read(c)?;
    let kind = GrantKind::from_tag(c.u8()?).ok_or(Unpacked::Layout)?;
    // Env, Exec and Cred replay against the grants the root's startup
    // installs by its own ordinals, which an arriving grant's lacks.
    if matches!(kind, GrantKind::Env | GrantKind::Exec | GrantKind::Cred) {
        return Err(Unpacked::Unsupported(RULED_GRANT));
    }
    let stored = c.bytes()?.to_vec();
    let registry = at.registry.ok_or(Unpacked::Unsupported(NO_FILES))?;
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    // A Net's snapshot holds its rules: the run pins them, and its
    // operations here read them by this ordinal.
    if kind == GrantKind::Net {
        let rules = hirsel_rt_host::net::RulesStorage::new(format::read_net_snapshot(&stored)?);
        live.replay_net_rules
            .insert(ordinal as usize, rules.handle());
        registry
            .run_grants()
            .unit_net_rules
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(rules);
    }
    // A read-only Dir keeps its restriction where it arrives: its word
    // carries the right a write refuses at, and its grant keeps the
    // read-only bit, so a value that carries it on snapshots it again.
    let read_only = kind == GrantKind::Dir && stored == [1];
    let grant = super::super::item_grants::CrossGrant::granted(kind, stored);
    live.grants.insert(ordinal as usize, grant);
    let word = registry.grant(at.provider, handle(at.generation, ordinal as usize));
    Ok(if read_only {
        word | hirsel_core_ids::host_op::DIR_READ_ONLY
    } else {
        word
    })
}

fn marker_capability(
    live: &mut Live,
    at: Receiver<'_>,
    c: &mut format::Cursor<'_>,
    source: &mut OrdinalSource<'_>,
) -> Result<u64, Unpacked> {
    let ordinal = source.read(c)?;
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    let kind = GrantKind::from_tag(c.u8()?).ok_or(Unpacked::Layout)?;
    if !matches!(kind, GrantKind::Foreign | GrantKind::Telemetry) {
        return Err(Unpacked::Layout);
    }
    let slot_index = usize::try_from(c.varint()?).map_err(|_| Unpacked::Layout)?;
    if at.run_config.is_null() {
        return Err(Unpacked::Layout);
    }
    // SAFETY: `at.run_config` is pinned by the run for its entire lifetime.
    let word = unsafe {
        hirsel_rt_host::entry::hirsel_core_entry_grant(at.run_config, kind as u8, slot_index)
    };
    if word == 0 {
        return Err(Unpacked::Layout);
    }
    live.grants.insert(
        ordinal as usize,
        super::super::item_grants::CrossGrant::Marker {
            kind,
            slot_index: slot_index as u64,
        },
    );
    Ok(word)
}

fn served_dir(
    live: &mut Live,
    at: Receiver<'_>,
    c: &mut Cursor<'_>,
    source: &mut OrdinalSource<'_>,
) -> Result<u64, Unpacked> {
    let ordinal = source.read(c)?;
    let grant = format::ServedDirGrant::read(c)?;
    let dir = grant.dir;
    let word = if let Some(binding) = live.takes.dir_bindings.get_mut(&dir) {
        if ordinal != binding.ordinal as u64 {
            return Err(Unpacked::Layout);
        }
        match binding.word {
            Some(word) => word,
            None => {
                let registry = at.registry.ok_or(Unpacked::Unsupported(NO_FILES))?;
                let word = registry.grant(at.provider, handle(at.generation, binding.ordinal));
                binding.word = Some(word);
                word
            }
        }
    } else {
        // A Dir's home binds it before any other Unit can hold it, so an
        // unbound one never arrives there.
        if dir.home() == at.stream || ordinal != live.objects.len() as u64 + 1 {
            return Err(Unpacked::Layout);
        }
        let registry = at.registry.ok_or(Unpacked::Unsupported(NO_FILES))?;
        let ordinal = live.unit_object() as usize;
        let word = registry.grant(at.provider, handle(at.generation, ordinal));
        dir_grants::mounts::bind(
            live,
            dir,
            dir_grants::mounts::DirBinding {
                ordinal,
                word: Some(word),
            },
            None,
        );
        word
    };
    Ok(word | if grant.read_only { DIR_READ_ONLY } else { 0 })
}

fn virtual_clock(
    live: &mut Live,
    at: Receiver<'_>,
    c: &mut format::Cursor<'_>,
    source: &mut OrdinalSource<'_>,
) -> Result<u64, Unpacked> {
    let ordinal = source.read(c)?;
    let home = format::ClockHome::read(c)?;
    if let Some(binding) = live.takes.virtual_clocks.get(&home) {
        return (ordinal == binding.ordinal as u64)
            .then_some(binding.word)
            .ok_or(Unpacked::Layout);
    }
    // A home Unit can only receive back a Clock it has already created. Other
    // Units may replay alone, with no tape for the clock's home.
    if home.stream == at.stream || ordinal != live.objects.len() as u64 + 1 {
        return Err(Unpacked::Layout);
    }
    let registry = at.registry.ok_or(Unpacked::Unsupported(NO_FILES))?;
    let ordinal = live.unit_object() as usize;
    let word = registry.grant(at.provider, handle(at.generation, ordinal));
    clock_grants::bind(live, home, clock_grants::Binding { ordinal, word }, None);
    Ok(word)
}

/// Whether this replay reads a tape of another revision (`--diagnose`).
static ACROSS: AtomicBool = AtomicBool::new(false);

/// The replay reads a tape whose revision is not the replaying build's.
pub(in crate::tape) fn set_across(differs: bool) {
    ACROSS.store(differs, Relaxed);
}

/// A client from its snapshot after the tag (recording.md, "Snapshots"): a
/// stand-in with the item layout of the connection it names, numbered where
/// it arrives. A tape of another revision is refused: its recorded layout
/// need not be the replaying send site's.
fn client(live: &mut Live, c: &mut format::Cursor<'_>) -> Result<u64, Unpacked> {
    if c.u8()? != 0 {
        return Err(Unpacked::Layout);
    }
    if ACROSS.load(Relaxed) {
        return Err(Unpacked::Unsupported(ACROSS_CLIENT));
    }
    let ordinal = c.varint()?;
    let stream = c.u32()?;
    let of = c.varint()?;
    let [cap, room, logical, bytes] = [c.u64()?, c.u64()?, c.u64()?, c.u64()?];
    let rows = c.varint()?;
    let mut owners = Vec::new();
    for _ in 0..rows {
        owners.push([c.varint()?, c.varint()?, c.varint()?, c.varint()?]);
    }
    if owners
        .iter()
        .any(|o| o[1] == hirsel_core_layout::cross::RESOURCE)
    {
        return Err(Unpacked::Unsupported("a resource crossing"));
    }
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    let (conn, word) =
        hirsel_rt_kernel::units_lang::replay::stand_in(cap, logical, room, bytes, &owners)
            .ok_or(Unpacked::Layout)?;
    let of = super::super::StandIn {
        stream,
        ordinal: of,
        cap,
        room,
        logical,
        bytes,
        owners,
    };
    super::super::stand_in(live, conn, word as usize, ordinal, of);
    Ok(word)
}

/// A keyless media slot, using its birth and its ordinal in the receiving
/// stream. A share born in the receiving stream holds that unit's charge again.
fn media(
    live: &mut Live,
    receiving: u32,
    grants: Option<&RunGrants>,
    c: &mut format::Cursor<'_>,
) -> Result<u64, Unpacked> {
    let tag = c.u8()?;
    let ordinal = c.varint()?;
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    let stream = c.u32()?;
    let delivery = c.varint()?;
    let admission = if delivery == 0 { c.varint()? } else { 0 };
    let grants = grants.ok_or(Unpacked::Unsupported(NO_FILES))?;
    let origin = hirsel_rt_host::media::Origin::arrived((stream, delivery, admission), ordinal);
    let group = match tag {
        8 => Group::from_case(c.u8()?.into()).ok_or(Unpacked::Layout)?,
        9..=12 => return Ok(hirsel_rt_host::media::restore(tag, origin, c)?),
        _ => return Err(Unpacked::Layout),
    };
    let ticket = hirsel_rt_host::media::run_state(grants)
        .agreements
        .arrived_share();
    let charge = (stream == receiving)
        .then(|| hirsel_rt_host::media::returned(grants, (stream, delivery, admission)))
        .flatten();
    Ok(hirsel_rt_host::media::hold(
        hirsel_rt_host::secret::key_share::Share {
            key: None,
            ticket: hirsel_rt_host::secret::key_share::RegistryTicket::new(ticket),
            origin: (2, ordinal),
            charge,
            tape: origin,
            group,
        },
    ))
}

/// A `Shared` holder from its snapshot after the tag (recording.md, "Snapshots"):
/// tag 1, its arriving ordinal (inline or from enclosing `nested_ords`), home
/// stream, home ordinal, and `BLOB_STREAM` SHA-256 digest (plus `nested_ords`
/// at top level). Fetches the `SharedPayload` blob, recursively unpacks any
/// nested handles, and allocates a per-unit replay stand-in node.
fn shared_with(
    live: &mut Live,
    at: Receiver<'_>,
    c: &mut format::Cursor<'_>,
    mut source: OrdinalSource<'_>,
    stack: &mut Vec<[u8; 32]>,
) -> Result<u64, Unpacked> {
    if c.u8()? != 1 {
        return Err(Unpacked::Layout);
    }
    let ordinal = source.read(c)?;
    let home_stream = c.u32()?;
    let home_ordinal = c.varint()?;
    let blob_digest = c.fixed::<32>()?;
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    match source {
        OrdinalSource::Inline => {
            let nested_count = usize::try_from(c.varint()?).map_err(|_| Unpacked::Layout)?;
            let mut nested_ords = Vec::with_capacity(nested_count.min(1024));
            for _ in 0..nested_count {
                nested_ords.push(c.varint()?);
            }
            let mut iter = nested_ords.into_iter();
            let node = unpack_shared_blob(
                live,
                at,
                home_stream,
                home_ordinal,
                blob_digest,
                ordinal,
                &mut iter,
                stack,
            )?;
            if iter.next().is_some() {
                return Err(Unpacked::Layout);
            }
            Ok(node)
        }
        OrdinalSource::Nested(iter) => unpack_shared_blob(
            live,
            at,
            home_stream,
            home_ordinal,
            blob_digest,
            ordinal,
            iter,
            stack,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn unpack_shared_blob(
    live: &mut Live,
    at: Receiver<'_>,
    home_stream: u32,
    home_ordinal: u64,
    blob_digest: [u8; 32],
    ordinal: u64,
    nested_ords: &mut std::vec::IntoIter<u64>,
    stack: &mut Vec<[u8; 32]>,
) -> Result<u64, Unpacked> {
    if stack.contains(&blob_digest) {
        return Err(Unpacked::Fault(Fault::Corrupt));
    }
    let (kind, body) = at.blobs.get(&blob_digest).map_err(Unpacked::Fault)?;
    if kind != format::BlobKind::SharedPayload {
        return Err(Unpacked::Fault(Fault::Corrupt));
    }
    let payload =
        format::SharedPayload::decode(&body).map_err(|_| Unpacked::Fault(Fault::Corrupt))?;
    if ACROSS.load(Relaxed) && !payload.owners.is_empty() {
        return Err(Unpacked::Unsupported(ACROSS_SHARED));
    }
    let bytes = usize::try_from(payload.flat_bytes).map_err(|_| Unpacked::Layout)?;
    stack.push(blob_digest);
    let unpacked = (|| -> Result<Vec<u8>, Unpacked> {
        let mut vc = format::Cursor::new(payload.value.bytes());
        let plain = vc.bytes()?;
        let parts = vc.varint()?;
        let flat = if parts == 0 {
            if plain.len() != bytes || !vc.done() {
                return Err(Unpacked::Layout);
            }
            plain.to_vec()
        } else {
            let flat = super::packed_body(
                plain,
                parts,
                &mut vc,
                vec![0; bytes],
                (0, bytes),
                &payload.owners,
                &mut |kind, c| {
                    word_with(live, at, kind, c, OrdinalSource::Nested(nested_ords), stack)
                },
            )?;
            if !vc.done() {
                return Err(Unpacked::Layout);
            }
            flat
        };
        Ok(flat)
    })();
    stack.pop();
    let flat = unpacked?;
    // SAFETY: `flat` holds `bytes` flat bytes plus live `SEQ` element bytes laid out by `payload.owners`.
    let node = unsafe { hirsel_rt_kernel::shared::replay_stand_in(&flat, bytes, &payload.owners) }
        as usize;
    if ordinal != 0 {
        live.takes.nodes.insert(node, ordinal);
    }
    live.takes.stand_in_nodes.insert(
        node,
        super::super::StandInNode {
            home_stream,
            home_ordinal,
            blob_digest,
            bytes: payload.flat_bytes,
            owners: payload.owners,
            dir_mounts: Vec::new(),
        },
    );
    Ok(node as u64)
}

/// A `Publisher[T]` (tag 16) or `Reader[T]` (tag 17) from its snapshot after
/// the part tag: creates an uncharged replay stand-in `PostedRoot` bound to
/// `(home_stream, home_reg_ord)` (initialized at `current_version` for
/// `Publisher`, `1` for `Reader`).
fn posted_handle(
    live: &mut Live,
    c: &mut format::Cursor<'_>,
    is_publisher: bool,
) -> Result<u64, Unpacked> {
    let expected_tag = if is_publisher {
        format::POSTED_PUBLISHER
    } else {
        format::POSTED_READER
    };
    if c.u8()? != expected_tag {
        return Err(Unpacked::Layout);
    }
    let ordinal = c.varint()?;
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    let home_stream = c.u32()?;
    let home_reg_ord = c.varint()?;
    if home_reg_ord == 0 {
        return Err(Unpacked::Layout);
    }
    let version = if is_publisher {
        let v = c.varint()?;
        if v == 0 {
            return Err(Unpacked::Layout);
        }
        v
    } else {
        1
    };
    let flat_bytes = c.varint()?;
    let row_count = usize::try_from(c.varint()?).map_err(|_| Unpacked::Layout)?;
    let mut owners = Vec::with_capacity(row_count.min(1024));
    for _ in 0..row_count {
        owners.push([c.varint()?, c.varint()?, c.varint()?, c.varint()?]);
    }
    if ACROSS.load(Relaxed) && !owners.is_empty() {
        return Err(Unpacked::Unsupported(ACROSS_SHARED));
    }
    // SAFETY: allocates an uncharged 64-byte stand-in `PostedRoot` on host heap.
    let root = unsafe { hirsel_rt_kernel::posted::replay_stand_in(version) } as usize;
    let key = (home_stream, home_reg_ord);
    if is_publisher {
        live.takes.posted_publishers.insert(key, ordinal);
    } else {
        live.takes
            .posted_readers
            .entry(key)
            .or_default()
            .push(ordinal);
    }
    live.takes.replay_posted_roots.insert(
        root,
        super::super::posted::ReplayPostedRoot {
            home_stream,
            home_reg_ord,
            flat_bytes,
            owners,
            homed: false,
        },
    );
    Ok(root as u64)
}

/// Unpack a `SharedPayload` blob referenced by `Arrival::PostedRead` into a
/// per-unit uncharged `Shared[T]` stand-in, consuming all `nested_ordinals`.
pub(in crate::tape) fn unpack_posted_shared(
    live: &mut Live,
    at: Receiver<'_>,
    home_stream: u32,
    blob_digest: [u8; 32],
    nested_ordinals: Vec<u64>,
) -> Result<u64, Unpacked> {
    let mut iter = nested_ordinals.into_iter();
    let mut stack = Vec::new();
    let node = unpack_shared_blob(
        live,
        at,
        home_stream,
        0,
        blob_digest,
        0,
        &mut iter,
        &mut stack,
    )?;
    if iter.next().is_some() {
        return Err(Unpacked::Layout);
    }
    Ok(node)
}

/// A TCP `Socket` (tag 2) or `Listener` (tag 3) from its snapshot after the
/// tag (recording.md, "Snapshots").
fn socket(live: &mut Live, c: &mut format::Cursor<'_>) -> Result<u64, Unpacked> {
    let tag = c.u8()?;
    if tag == 4 {
        return Err(Unpacked::Unsupported(UDP_SOCKET));
    }
    if !matches!(tag, 2 | 3) {
        return Err(Unpacked::Layout);
    }
    let ordinal = c.varint()?;
    let snapshot = super::super::crossing::parse_snapshot(tag, c)?;
    if ordinal != live.unit_object() {
        return Err(Unpacked::Layout);
    }
    live.sockets.insert(ordinal as usize, snapshot);
    let key = ordinal << 2;
    live.takes
        .arrived_sockets
        .push((key, super::super::crossing::snapshot_origin(snapshot)));
    Ok(key)
}

const DERIVED: &str = "a value holding a Secret derived or unwrapped in another unit";
const NO_FILES: &str =
    "a value holding a capability, a Secret or a media handle in a unit without host files";
const VIRTUAL: &str = "a value holding a capability of virtual construction";
const RULED_GRANT: &str = "a value holding an Env, Exec or Cred capability";
const ACROSS_SHARED: &str = "a Shared holder with owners arriving in a replay of another revision";
const UDP_SOCKET: &str = "a value holding a UdpSocket";
const ACROSS_CLIENT: &str = "a client arriving in a replay of another revision";
