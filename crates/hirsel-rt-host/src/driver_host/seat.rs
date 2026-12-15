//! Provider-private Store authority (DRV-5 "Store authority").
//!
//! The validated private request alone selects the backing. A Seat is scoped
//! to one operation and one approved Store identity, is transferred once to its
//! owner, and is never replaced by the approved directory: a missing or
//! mismatched Seat refuses with [`StoreRefusal::NoSeat`] before any open.

/// The approved Store identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StoreId(pub [u8; 32]);

/// The backing the validated private request selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backing {
    /// The approved directory.
    Directory,
    /// Remote backing through the launcher's inherited Seat.
    Seat,
}

/// A Store-opening request from the selected operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreRequest<'a> {
    pub operation: &'a str,
    pub store: StoreId,
    pub backing: Backing,
}

/// An inherited Seat: the rights to one Store for one operation.
#[derive(Debug, PartialEq, Eq)]
pub struct Seat {
    pub operation: String,
    pub store: StoreId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreRefusal {
    /// Seat backing without a Seat for this operation and Store.
    NoSeat,
}

/// Opens the two backings. Only [`open_store`] chooses between them.
pub trait StoreOpener {
    type Store;
    fn directory(&mut self, store: StoreId) -> Self::Store;
    fn seat(&mut self, seat: Seat) -> Self::Store;
}

/// Open the requested Store, consuming the Seat when it is the backing.
pub fn open_store<O: StoreOpener>(
    request: StoreRequest<'_>,
    seat: Option<Seat>,
    opener: &mut O,
) -> Result<O::Store, StoreRefusal> {
    match request.backing {
        Backing::Directory => Ok(opener.directory(request.store)),
        Backing::Seat => match seat {
            Some(seat) if seat.operation == request.operation && seat.store == request.store => {
                Ok(opener.seat(seat))
            }
            _ => Err(StoreRefusal::NoSeat),
        },
    }
}
