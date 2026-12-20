#[cfg(test)]
hirsel_guard::install!();

pub mod debug_bundle;
pub mod outcome;

pub const MAGIC: [u8; 8] = *b"HIRSOBS5";
pub const HEADER_BYTES: usize = 28;
/// One whole record, including its header. This is a stream-format limit, not
/// a transport chunk size.
pub const RECORD_BYTES: usize = 64 * 1024;
pub const PAYLOAD_BYTES: usize = RECORD_BYTES - HEADER_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Kind {
    Task = 1,
    State = 2,
    DispatchBegin = 3,
    DispatchEnd = 4,
    Wake = 5,
    HostBegin = 6,
    HostEnd = 7,
    IoBegin = 8,
    IoCallback = 9,
    IoPending = 10,
    IoEnd = 11,
    Mapping = 12,
    /// A sampled thread's stack: its thread id, the period in nanoseconds,
    /// flags (bit 0: truncated), the interrupted PC and each return address.
    CpuSample = 13,
    /// Loaded-code frames for the preceding sample: thread id, then per owned frame
    /// its sample address index, text offset, and two digest-prefix words.
    CodeFrames = 14,
    Alloc = 16,
    Peak = 17,
    BudgetScope = 18,
    ScopeStack = 19,
    MemoryMeta = 20,
    SlackMember = 21,
    ResidentSnapshot = 22,
    ResidentMember = 23,
    /// A stage boundary owned by one entity: stage, edge, entity kind, entity
    /// id, width, bytes and reason.
    Mark = 24,
    /// Membership: member kind and id, then container kind and id.
    Link = 25,
    /// A Unit's scheduling state: unit, state, cause and pending eligible work.
    UnitState = 26,
    /// A counter delta charged to one entity: counter, entity kind, entity id
    /// and value.
    Counter = 27,
    /// Records the writer dropped since its last stored record: cause, count
    /// and the first and last drop times.
    Gap = 28,
    /// A Unit's cumulative time in one scheduling state since the capture
    /// began, as the scheduler measured it: unit, state, cause, nanoseconds
    /// and entries. A later record replaces the earlier total for the same
    /// unit, state and cause.
    UnitTime = 29,
    Snapshot = 31,
    End = u16::MAX - 1,
    Loss = u16::MAX,
}

impl Kind {
    pub const fn is_memory(self) -> bool {
        matches!(
            self,
            Self::Alloc
                | Self::Peak
                | Self::BudgetScope
                | Self::ScopeStack
                | Self::MemoryMeta
                | Self::SlackMember
                | Self::ResidentSnapshot
                | Self::ResidentMember
        )
    }

    /// Records a capture without `--tasks` still keeps.
    pub const fn is_untimed(self) -> bool {
        self.is_memory() || matches!(self, Self::CpuSample | Self::CodeFrames | Self::Gap)
    }
}

macro_rules! vocabulary {
    ($($(#[$doc:meta])* $ty:ident { $($name:ident = $value:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u64)]
        pub enum $ty {
            $($name = $value,)*
        }

        impl $ty {
            pub fn from_wire(code: u64) -> Option<Self> {
                match code {
                    $($value => Some(Self::$name),)*
                    _ => None,
                }
            }
        }
    )*};
}

vocabulary! {
    /// What a bounded numeric join ID names. IDs carry no payload.
    Entity {
        Request = 1,
        Unit = 2,
        Task = 3,
        Batch = 4,
        Group = 5,
        Sync = 6,
        DurablePrefix = 7,
        Reply = 8,
    }
    Stage {
        Request = 1,
        SdkSubmit = 2,
        Issue = 3,
        SocketWrite = 4,
        SocketRead = 5,
        FrontAdmit = 6,
        Serve = 7,
        HeadQueue = 8,
        HeadRun = 9,
        Store = 10,
        Cut = 11,
        Seal = 12,
        LogIssue = 13,
        LogSync = 14,
        DurableRelease = 15,
        Output = 16,
        Receipt = 17,
        Resolve = 18,
        Refill = 19,
        // A batch from its last staged turn until a sealed journal group takes it.
        SealWait = 20,
        // A batch staged before an inline cut, for as long as the cut runs.
        CutWait = 21,
        // A sync from its acknowledgement until the Head takes that acknowledgement.
        ReleaseWait = 22,
    }
    Edge {
        Point = 0,
        Begin = 1,
        End = 2,
    }
    UnitState {
        Running = 1,
        Runnable = 2,
        Blocked = 3,
        Idle = 4,
        Ended = 5,
    }
    UnitCause {
        None = 0,
        Wake = 1,
        Timer = 2,
        Vacate = 3,
        Reply = 4,
        Sync = 5,
        Credit = 6,
    }
    Counter {
        Operations = 1,
        Turns = 2,
        Wakes = 3,
        Frames = 4,
        Bytes = 5,
        Hashes = 6,
        Copies = 7,
        Allocs = 8,
        JournalGroups = 9,
        Syncs = 10,
        CutEvents = 11,
    }
    MarkReason {
        None = 0,
        Commit = 1,
        Rollback = 2,
        Refused = 3,
        Abandoned = 4,
    }
}

/// Why the writer dropped records. `Lost` means both chunks awaited the drain.
/// `Omitted` means a record exceeded a chunk or the writer was already in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum GapCause {
    Lost = 1,
    Omitted = 2,
    Evicted = 3,
}

pub fn payload_bytes(words: usize, bytes: usize) -> Option<usize> {
    words
        .checked_mul(8)?
        .checked_add(bytes)
        .filter(|&size| size <= PAYLOAD_BYTES)
}
