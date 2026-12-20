use hirsel_client::codec::{CodecError, Wire};
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Table,
    Cell,
    Log,
}

/// Whether the Place publishes a slot's key boundaries. An opaque slot answers only `rows`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disclosure {
    Opaque,
    Disclosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotDescriptor {
    pub name: &'static str,
    pub kind: SlotKind,
    pub disclosure: Disclosure,
}

/// Which scoped reads a slot answers, fixed by its kind and disclosure.
pub mod access {
    pub struct Opaque;
    /// A disclosed table, sequence table or groups slot.
    pub struct Keyed;
    pub struct Log;
    pub struct Cell;

    /// `point` and `range` over a disclosed key space.
    pub trait Ordered {}
    impl Ordered for Keyed {}
    impl Ordered for Log {}

    /// `tail` over a disclosed log suffix.
    pub trait Suffix {}
    impl Suffix for Log {}

    /// `cell` over a disclosed cell.
    pub trait Unit {}
    impl Unit for Cell {}
}

/// A typed handle on one slot of one query. `Access` decides which scoped reads accept it.
pub struct Slot<Key, Value, Access> {
    pub index: u16,
    marker: PhantomData<fn() -> (Key, Value, Access)>,
}

impl<Key, Value, Access> Slot<Key, Value, Access> {
    pub const fn new(index: u16) -> Self {
        Self {
            index,
            marker: PhantomData,
        }
    }
}

impl<Key, Value, Access> Clone for Slot<Key, Value, Access> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Key, Value, Access> Copy for Slot<Key, Value, Access> {}

/// An endpoint of a scoped range, in the slot's ordered key encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound<Key> {
    Unbounded,
    Included(Key),
    Excluded(Key),
}

/// The public input a read lacks. It names only the published slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Demand {
    pub slot: u16,
}

/// A scoped read over one image: a value proved by that image, or the public data it lacks.
/// An authorized miss is `Known(None)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read<T> {
    Known(T),
    NeedsData(Demand),
}

/// Reads over one immutable query image, each answered only within the published domain. A key
/// that does not encode, or a row that does not decode, is a codec error.
pub trait Scope {
    fn rows<Key: Wire, Value: Wire, Access>(
        &self,
        slot: Slot<Key, Value, Access>,
    ) -> Result<Read<Vec<Value>>, CodecError>;
    fn point<Key: Wire, Value: Wire, Access: access::Ordered>(
        &self,
        slot: Slot<Key, Value, Access>,
        key: &Key,
    ) -> Result<Read<Option<Value>>, CodecError>;
    fn range<Key: Wire, Value: Wire, Access: access::Ordered>(
        &self,
        slot: Slot<Key, Value, Access>,
        lo: Bound<Key>,
        hi: Bound<Key>,
    ) -> Result<Read<Vec<Value>>, CodecError>;
    fn tail<Key: Wire, Value: Wire, Access: access::Suffix>(
        &self,
        slot: Slot<Key, Value, Access>,
        n: u64,
    ) -> Result<Read<Vec<Value>>, CodecError>;
    fn cell<Key: Wire, Value: Wire, Access: access::Unit>(
        &self,
        slot: Slot<Key, Value, Access>,
    ) -> Result<Read<Option<Value>>, CodecError>;
}
