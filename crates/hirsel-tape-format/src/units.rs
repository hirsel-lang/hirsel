//! The format-14 bodies carried by helper headers, TAKE and helper END.
use super::{Corrupt, Cursor, EndKind, put_varint};

#[path = "units_entry.rs"]
mod entry;
#[path = "units_take.rs"]
mod take;
pub use entry::{Entry, EntryBody, HelperEnding};
pub(super) use entry::{carrier, put_carrier};
pub use take::TakeBody;
use take::decode;

/// Capability snapshot carrying a home stream and object ordinal.
pub const HOMED_CAPABILITY: u8 = 13;
/// Capability snapshot carrying an entry marker (`Foreign` or `Telemetry`) and slot index.
pub const MARKER_CAPABILITY: u8 = 15;
/// Cross-unit published register `Publisher[T]` snapshot (format 36).
pub const POSTED_PUBLISHER: u8 = 16;
/// Cross-unit published register `Reader[T]` snapshot (format 36).
pub const POSTED_READER: u8 = 17;
const CLOCK_KIND: u8 = 2;

/// The stream and ordinal assigned to a virtual Clock at construction.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub struct ClockHome {
    pub stream: u32,
    pub ordinal: u32,
}

impl ClockHome {
    /// Read the body after the receiver-assigned ordinal.
    pub fn read(c: &mut Cursor<'_>) -> Result<Self, Corrupt> {
        if c.u8()? != CLOCK_KIND {
            return Err(Corrupt);
        }
        let stream = c.u32()?;
        let ordinal = u32::try_from(c.varint()?).map_err(|_| Corrupt)?;
        if ordinal == 0 {
            return Err(Corrupt);
        }
        Ok(Self { stream, ordinal })
    }

    pub fn put(self, out: &mut Vec<u8>) {
        out.push(CLOCK_KIND);
        out.extend_from_slice(&self.stream.to_le_bytes());
        put_varint(out, u64::from(self.ordinal));
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TakePoint {
    Operation,
    Pump,
}

impl TakePoint {
    pub(super) fn from_head(head: u8) -> Self {
        if head & super::PUMP == 0 {
            Self::Operation
        } else {
            Self::Pump
        }
    }

    pub(super) const fn bit(self) -> u8 {
        match self {
            Self::Operation => 0,
            Self::Pump => super::PUMP,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum Arrival<'a> {
    /// Inbox ordinal, sender stream, per-(sender, inbox) FIFO send sequence, and value.
    Item(u64, u32, u64, Value<'a>),
    Close(u64),
    SealAnswer(u64),
    Settlement(u64, Settlement<'a>),
    /// The helper's ordinal, its outcome, its unused step grant (MEM-30),
    /// the run grants its owner keeps charged through its own end, and its
    /// survivors.
    HelperEnd(u64, HelperOutcome<'a>, u64, u64, Vec<Survivor>),
    /// Making stream, connection ordinal there, retained header, unused room.
    LastRelease(u32, u64, u64, u64),
    /// Home stream and node ordinal there.
    SharedRelease(u32, u64),
    Cancel,
    Refund(Credit),
    /// NET-20: the shared receive, by its ordinal among the unit's, has
    /// something to take. Taken at a scheduler pump.
    SharedReady(u64),
    /// NET-20: one take from the shared receive of that ordinal: the
    /// socket's name there and what was taken. Taken in the operation.
    SharedTaken(u64, u64, Taken<'a>),
    /// NET-20: one answer on a write half lent to the shared receive of that
    /// ordinal: the half's name there and what it got. Taken in the operation.
    SharedSent(u64, u64, Sent),
    /// P2 `posted.read` / `posted.read_if_newer`: observed version, optional
    /// `BLOB_STREAM` digest, inline run-length `repeat_count >= 1`, and any
    /// nested handle receiver ordinals. Taken at its own call site.
    PostedRead(PostedRead),
    /// P2 `Posted` root's last-handle release at its home (or owner after home ended).
    PostedRelease(u32, u64),
}

/// Which `posted` read operation produced an [`Arrival::PostedRead`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PostedReadKind {
    Read = 0,
    ReadIfNewerSome = 1,
    ReadIfNewerNone = 2,
}

impl PostedReadKind {
    pub const fn tag(self) -> u8 {
        self as u8
    }

    pub fn read(tag: u8) -> Result<Self, Corrupt> {
        match tag {
            0 => Ok(Self::Read),
            1 => Ok(Self::ReadIfNewerSome),
            2 => Ok(Self::ReadIfNewerNone),
            _ => Err(Corrupt),
        }
    }
}

/// Wire body of [`Arrival::PostedRead`] (format 36).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PostedRead {
    pub reader_ordinal: u64,
    pub home_stream: u32,
    pub home_reg_ord: u64,
    pub kind: PostedReadKind,
    pub version: u64,
    pub blob_digest: Option<[u8; 32]>,
    pub repeat_count: u64,
    pub nested_ordinals: Vec<u64>,
}

impl Arrival<'_> {
    /// Whether a replay takes this arrival at the site that asks for it, not
    /// at a unit's general take.
    pub fn own_site(&self) -> bool {
        matches!(
            self,
            Self::Refund(_)
                | Self::SharedReady(_)
                | Self::SharedTaken(..)
                | Self::SharedSent(..)
                | Self::PostedRead(_)
        )
    }
}

/// What a lent write half answered. A send that would block is not written:
/// it took nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sent {
    /// A send or commit took this many of the offered bytes.
    Committed(u64),
    /// A send or commit failed with this errno and took nothing.
    Failed(u32),
    /// The half's wake was taken, with the bytes a pending send committed.
    Woke(u64),
}

/// What one take from a shared receive got.
#[derive(Debug, Eq, PartialEq)]
pub enum Taken<'a> {
    Bytes(&'a [u8]),
    /// The peer ended the stream.
    Ended,
    /// The socket failed with this errno.
    Failed(u32),
}

#[derive(Debug, Eq, PartialEq)]
pub enum Settlement<'a> {
    /// Accepted waiting send with its assigned per-(sender, inbox) FIFO sequence.
    Accepted(u64),
    Closed(Value<'a>),
    Withdrawn,
}

/// A `refund` take; `counted` marks the release of a counted charge.
#[derive(Debug, Eq, PartialEq)]
pub struct Credit {
    pub limit: u64,
    pub amount: u64,
    pub counted: bool,
}

/// What a helper-end survivor is. A `Secret` designation and sealed bytes
/// carry their designation's origin kind; no other kind has one. The order
/// is the wire's: by kind tag, then origin kind.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SurvivorKind {
    Connection,
    Shared,
    Designation { origin: u8 },
    KeyObject,
    Agreement,
    UdpPool,
    GroupQueue,
    Sealed { origin: u8 },
    Posted,
}

impl SurvivorKind {
    pub fn tag(self) -> u8 {
        match self {
            Self::Connection => 0,
            Self::Shared => 1,
            Self::Designation { .. } => 2,
            Self::KeyObject => 3,
            Self::Agreement => 4,
            Self::UdpPool => 5,
            Self::GroupQueue => 6,
            Self::Sealed { .. } => 7,
            Self::Posted => 8,
        }
    }

    pub fn origin(self) -> Option<u8> {
        match self {
            Self::Designation { origin } | Self::Sealed { origin } => Some(origin),
            _ => None,
        }
    }

    fn read(c: &mut Cursor<'_>) -> Result<Self, Corrupt> {
        Ok(match c.u8()? {
            0 => Self::Connection,
            1 => Self::Shared,
            2 => Self::Designation { origin: tag(c, 8)? },
            3 => Self::KeyObject,
            4 => Self::Agreement,
            5 => Self::UdpPool,
            6 => Self::GroupQueue,
            7 => Self::Sealed { origin: tag(c, 8)? },
            8 => Self::Posted,
            _ => return Err(Corrupt),
        })
    }
}

/// A survivor's name: what it is, the stream that made it or is its home,
/// and its ordinal in that stream.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SurvivorName {
    pub kind: SurvivorKind,
    pub stream: u32,
    pub ordinal: u64,
}

/// A charge the owner keeps at a helper's end. The derived order is the
/// wire's: (kind, origin kind, stream, ordinal, amount).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Survivor {
    pub name: SurvivorName,
    pub amount: u64,
}

impl Survivor {
    fn read(c: &mut Cursor<'_>) -> Result<Self, Corrupt> {
        Ok(Self {
            name: SurvivorName {
                kind: SurvivorKind::read(c)?,
                stream: c.u32()?,
                ordinal: c.varint()?,
            },
            amount: c.u64()?,
        })
    }

    fn put(&self, out: &mut Vec<u8>) {
        out.push(self.name.kind.tag());
        out.extend(self.name.kind.origin());
        out.extend_from_slice(&self.name.stream.to_le_bytes());
        put_varint(out, self.name.ordinal);
        out.extend_from_slice(&self.amount.to_le_bytes());
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Cause<'a> {
    pub kind: u8,
    pub site: u64,
    pub detail: CauseDetail<'a>,
}

impl Cause<'_> {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(self.kind);
        out.extend_from_slice(&self.site.to_le_bytes());
        match self.detail {
            CauseDetail::None => {}
            CauseDetail::Fail { message, capacity } => {
                put_varint(out, message.len() as u64);
                out.extend_from_slice(message);
                put_varint(out, capacity);
            }
            CauseDetail::Capacity {
                requested,
                available,
            } => {
                out.extend_from_slice(&requested.to_le_bytes());
                out.extend_from_slice(&available.to_le_bytes());
            }
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum CauseDetail<'a> {
    None,
    /// The message's text and its `String` capacity: 0 for static text, which
    /// no limit pays for. The capacity is what the join charges for the text.
    Fail {
        message: &'a [u8],
        capacity: u64,
    },
    Capacity {
        requested: u64,
        available: u64,
    },
}

#[derive(Debug, Eq, PartialEq)]
pub enum HelperOutcome<'a, ResultValue = Value<'a>> {
    Returned(ResultValue),
    Failed(Vec<Cause<'a>>),
    Cancelled(Vec<Cause<'a>>),
    Deadlock(u64),
}

impl<'a, V> HelperOutcome<'a, V> {
    pub fn kind(&self) -> EndKind {
        match self {
            Self::Returned(_) => EndKind::Returned,
            Self::Failed(_) => EndKind::Failed,
            Self::Cancelled(_) => EndKind::Cancelled,
            Self::Deadlock(_) => EndKind::Deadlock,
        }
    }

    /// The same outcome with its result, if any, as `f` gives it.
    pub fn map<W>(self, f: impl FnOnce(V) -> W) -> HelperOutcome<'a, W> {
        match self {
            Self::Returned(v) => HelperOutcome::Returned(f(v)),
            Self::Failed(c) => HelperOutcome::Failed(c),
            Self::Cancelled(c) => HelperOutcome::Cancelled(c),
            Self::Deadlock(n) => HelperOutcome::Deadlock(n),
        }
    }

    /// The outcome's body after its kind; `value` writes a result.
    fn put(&self, out: &mut Vec<u8>, value: impl FnOnce(&V) -> &[u8]) {
        match self {
            Self::Returned(v) => out.extend_from_slice(value(v)),
            Self::Failed(causes) | Self::Cancelled(causes) => {
                put_varint(out, causes.len() as u64);
                for cause in causes {
                    cause.put(out);
                }
            }
            Self::Deadlock(events) => put_varint(out, *events),
        }
    }
}

/// A value's checked wire bytes. Part order and the layout of plain bytes
/// are interpreted only once the receiver knows their type.
#[derive(Debug, Eq, PartialEq)]
pub struct Value<'a>(&'a [u8]);

impl<'a> Value<'a> {
    pub fn decode(bytes: &'a [u8]) -> Result<Self, Corrupt> {
        decode(bytes, read_value)
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.0
    }

    /// The served Dir mounts held directly by this value, in part order.
    pub fn dir_mounts(&self) -> Vec<super::DirMount> {
        dir_mounts(self.0, true)
    }

    /// The `BLOB_STREAM` SHA-256 digests referenced by `Shared` snapshots in this value.
    pub fn shared_digests(&self) -> Vec<[u8; 32]> {
        shared_digests(self.0, true)
    }

    pub fn canonical(&self) -> Vec<u8> {
        let mut c = Cursor::new(self.0);
        let mut canonical = Vec::new();
        let mut start = 0;
        scan_value(
            &mut c,
            true,
            |span| {
                let (s, e) = match span {
                    OrdinalSpan::Replace(s, e) | OrdinalSpan::Strip(s, e) => (s, e),
                };
                canonical.extend_from_slice(&self.0[start..s]);
                start = e;
            },
            |_| {},
            |_| {},
        )
        .ok()
        .expect("a checked value");
        canonical.extend_from_slice(&self.0[start..]);
        canonical
    }

    /// This value with its snapshot ordinals (including nested `Shared`
    /// receiver ordinals), in the order they are written, replaced by
    /// `ordinals`: the receiving unit's form of a value whose sender wrote
    /// ordinal 0 in each.
    pub fn with_ordinals(&self, ordinals: &[u64]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.0.len());
        let mut start = 0;
        let mut next = ordinals.iter();
        scan_value(
            &mut Cursor::new(self.0),
            true,
            |span| {
                if let OrdinalSpan::Replace(s, e) = span {
                    out.extend_from_slice(&self.0[start..s]);
                    put_varint(&mut out, *next.next().expect("an ordinal per snapshot"));
                    start = e;
                }
            },
            |_| {},
            |_| {},
        )
        .ok()
        .expect("a checked value");
        out.extend_from_slice(&self.0[start..]);
        out
    }
}

/// A crossed value without receiver-assigned snapshot ordinals.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CanonicalValue<'a>(&'a [u8]);

impl<'a> CanonicalValue<'a> {
    pub fn decode(bytes: &'a [u8]) -> Result<Self, Corrupt> {
        decode(bytes, read_canonical_value)
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.0
    }

    pub fn dir_mounts(&self) -> Vec<super::DirMount> {
        dir_mounts(self.0, false)
    }

    /// The `BLOB_STREAM` SHA-256 digests referenced by `Shared` snapshots in this value.
    pub fn shared_digests(&self) -> Vec<[u8; 32]> {
        shared_digests(self.0, false)
    }
}

enum OrdinalSpan {
    /// Stripped by `canonical()`, replaced by `with_ordinals()`.
    Replace(usize, usize),
    /// Stripped by `canonical()`, preserved verbatim by `with_ordinals()`.
    Strip(usize, usize),
}

fn dir_mounts(bytes: &[u8], with_ordinals: bool) -> Vec<super::DirMount> {
    let mut mounts = Vec::new();
    scan_value(
        &mut Cursor::new(bytes),
        with_ordinals,
        |_| {},
        |mount| mounts.push(mount),
        |_| {},
    )
    .expect("a checked value");
    mounts
}

fn shared_digests(bytes: &[u8], with_ordinals: bool) -> Vec<[u8; 32]> {
    let mut digests = Vec::new();
    scan_value(
        &mut Cursor::new(bytes),
        with_ordinals,
        |_| {},
        |_| {},
        |digest| digests.push(digest),
    )
    .expect("a checked value");
    digests
}

fn read_canonical_value<'a>(c: &mut Cursor<'a>) -> Result<CanonicalValue<'a>, Corrupt> {
    let start = c.at;
    scan_value(c, false, |_| {}, |_| {}, |_| {})?;
    Ok(CanonicalValue(&c.bytes[start..c.at]))
}

fn read_value<'a>(c: &mut Cursor<'a>) -> Result<Value<'a>, Corrupt> {
    let start = c.at;
    scan_value(c, true, |_| {}, |_| {}, |_| {})?;
    Ok(Value(&c.bytes[start..c.at]))
}

fn scan_value(
    c: &mut Cursor<'_>,
    with_ordinals: bool,
    mut on_ordinal: impl FnMut(OrdinalSpan),
    mut mount: impl FnMut(super::DirMount),
    mut digest: impl FnMut([u8; 32]),
) -> Result<(), Corrupt> {
    c.bytes()?;
    let left = c.varint()?;
    for _ in 0..left {
        match c.u8()? {
            0 => {
                c.bytes()?;
            }
            2 => {
                if c.bytes()?.first() != Some(&hirsel_core_ids::CODE_IDENTITY_VERSION) {
                    return Err(Corrupt);
                }
            }
            1 => {
                let kind = c.u8()?;
                if with_ordinals {
                    let ordinal = c.at;
                    c.varint()?;
                    on_ordinal(OrdinalSpan::Replace(ordinal, c.at));
                }
                if kind == super::SERVED_DIR_CAPABILITY {
                    mount(super::ServedDirGrant::read(c)?.dir.mount);
                    continue;
                }
                if kind == 1 {
                    origin(c)?;
                    let d: [u8; 32] = c.fixed()?;
                    digest(d);
                    if with_ordinals {
                        let count_start = c.at;
                        let nested = c.varint()?;
                        on_ordinal(OrdinalSpan::Strip(count_start, c.at));
                        for _ in 0..nested {
                            let ord_start = c.at;
                            c.varint()?;
                            on_ordinal(OrdinalSpan::Replace(ord_start, c.at));
                        }
                    }
                    continue;
                }
                snapshot(c, kind)?;
            }
            _ => return Err(Corrupt),
        }
    }
    Ok(())
}

fn tag(c: &mut Cursor<'_>, max: u8) -> Result<u8, Corrupt> {
    let tag = c.u8()?;
    (tag <= max).then_some(tag).ok_or(Corrupt)
}

fn address(c: &mut Cursor<'_>) -> Result<(), Corrupt> {
    super::payload::address(c.take(19)?)
}

fn origin(c: &mut Cursor<'_>) -> Result<(), Corrupt> {
    c.u32()?;
    c.varint()?;
    Ok(())
}

fn media_origin(c: &mut Cursor<'_>) -> Result<(), Corrupt> {
    c.u32()?;
    if c.varint()? == 0 {
        c.varint()?;
    }
    Ok(())
}

fn profile(c: &mut Cursor<'_>) -> Result<u8, Corrupt> {
    let family = tag(c, 8)?;
    tag(c, if matches!(family, 6 | 7) { 0 } else { 2 })?;
    Ok(family)
}

fn grant(c: &mut Cursor<'_>) -> Result<super::GrantKind, Corrupt> {
    let kind = super::GrantKind::from_tag(c.u8()?).ok_or(Corrupt)?;
    super::grant::crosses(kind).then_some(kind).ok_or(Corrupt)
}

fn snapshot(c: &mut Cursor<'_>, kind: u8) -> Result<(), Corrupt> {
    match kind {
        0 => {
            origin(c)?;
            // `cap`, room `b`, the item's logical size and flat bytes.
            c.take(32)?;
            for _ in 0..c.varint()? {
                for _ in 0..4 {
                    c.varint()?;
                }
            }
        }
        2 => {
            let accepted = tag(c, 1)? == 1;
            address(c)?;
            let local = u16::from_le_bytes(c.fixed()?);
            if !accepted && local != 0 {
                return Err(Corrupt);
            }
            if tag(c, 1)? == 1 {
                super::tls_connect_payload(c.bytes()?)?;
            }
            tag(c, 3)?;
        }
        3 | 4 => {
            tag(c, 0)?;
            address(c)?;
            if kind == 4 && tag(c, 1)? == 1 {
                address(c)?;
            }
        }
        5 => {
            let kind = grant(c)?;
            super::blocks::capability_snapshot(kind, c.bytes()?)?;
        }
        6 => {
            grant(c)?;
            c.u32()?;
        }
        7 => {
            tag(c, 8)?;
            origin(c)?;
            let text = std::str::from_utf8(c.bytes()?).map_err(|_| Corrupt)?;
            let policy = hirsel_core_net::SecretPolicy::parse(text).ok_or(Corrupt)?;
            if policy.text() != text {
                return Err(Corrupt);
            }
        }
        8 => {
            media_origin(c)?;
            tag(c, 1)?;
        }
        9 => {
            media_origin(c)?;
            let family = profile(c)?;
            let side = tag(c, 3)?;
            tag(c, 1)?;
            c.take(16)?;
            tag(c, 31)?;
            tag(c, 1)?;
            for _ in 0..c.varint()? {
                hirsel_core_net::packet_schedule::Space::from_tag(u64::from(c.u8()?))
                    .map_err(|_| Corrupt)?;
                c.u64()?;
            }
            if family == 7 && side == 2 {
                let kid = c.u64()?;
                let bits = tag(c, hirsel_core_net::SframeDirection::MAX_BITS)?;
                if kid & ((1 << bits) - 1) != 0 {
                    return Err(Corrupt);
                }
            }
        }
        10..=12 => {
            media_origin(c)?;
            profile(c)?;
            hirsel_core_net::packet_schedule::Space::from_tag(u64::from(c.u8()?))
                .map_err(|_| Corrupt)?;
            match kind {
                10 => {
                    c.take(16)?;
                    if tag(c, 1)? == 1 {
                        c.u64()?;
                    }
                }
                12 => {
                    tag(c, 1)?;
                }
                _ => {}
            }
        }
        HOMED_CAPABILITY => {
            ClockHome::read(c)?;
        }
        MARKER_CAPABILITY => {
            match super::GrantKind::from_tag(c.u8()?) {
                Some(super::GrantKind::Foreign | super::GrantKind::Telemetry) => {}
                _ => return Err(Corrupt),
            }
            c.varint()?;
        }
        POSTED_PUBLISHER => {
            let _home_stream = c.u32()?;
            if c.varint()? == 0 || c.varint()? == 0 {
                return Err(Corrupt);
            }
            c.varint()?;
            for _ in 0..c.varint()? {
                for _ in 0..4 {
                    c.varint()?;
                }
            }
        }
        POSTED_READER => {
            let _home_stream = c.u32()?;
            if c.varint()? == 0 {
                return Err(Corrupt);
            }
            c.varint()?;
            for _ in 0..c.varint()? {
                for _ in 0..4 {
                    c.varint()?;
                }
            }
        }
        _ => return Err(Corrupt),
    }
    Ok(())
}

fn credit(c: &mut Cursor<'_>) -> Result<Credit, Corrupt> {
    let counted = tag(c, 1)? == 1;
    Ok(Credit {
        limit: c.varint()?,
        amount: c.u64()?,
        counted,
    })
}

fn causes<'a>(c: &mut Cursor<'a>) -> Result<Vec<Cause<'a>>, Corrupt> {
    let count = c.varint()?;
    if count == 0 {
        return Err(Corrupt);
    }
    (0..count)
        .map(|_| {
            let kind = tag(c, 8)?;
            let site = c.u64()?;
            let detail = match kind {
                4 => CauseDetail::Fail {
                    message: c.bytes()?,
                    capacity: c.varint()?,
                },
                6 => CauseDetail::Capacity {
                    requested: c.u64()?,
                    available: c.u64()?,
                },
                _ => CauseDetail::None,
            };
            Ok(Cause { kind, site, detail })
        })
        .collect()
}

fn outcome<'a, V>(
    c: &mut Cursor<'a>,
    kind: EndKind,
    value: impl FnOnce(&mut Cursor<'a>) -> Result<V, Corrupt>,
) -> Result<HelperOutcome<'a, V>, Corrupt> {
    Ok(match kind {
        EndKind::Returned => HelperOutcome::Returned(value(c)?),
        EndKind::Failed => HelperOutcome::Failed(causes(c)?),
        EndKind::Cancelled => HelperOutcome::Cancelled(causes(c)?),
        EndKind::Deadlock => HelperOutcome::Deadlock(c.varint()?),
    })
}
