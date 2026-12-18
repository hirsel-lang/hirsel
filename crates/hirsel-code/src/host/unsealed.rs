//! Only a Linux serving pool maps sealed text (PACK-4 step 6); elsewhere every
//! install copies its text.

use crate::{ContentHash, Refusal};
use hirsel_mod::{Module, VerifiedDelta};
use std::sync::Arc;

#[cfg(test)]
pub(crate) const SEALED_TEXT: bool = false;

pub(crate) enum SealedText {}

pub(crate) enum Request {}

pub(crate) type Overlays = ();

impl Request {
    pub(crate) fn unless(self, _: impl Fn(&ContentHash) -> bool) -> Self {
        match self {}
    }
}

/// The changed blocks of an edit, and the digest and sealed text of the live image
/// it edits.
pub(crate) type Edit<'a> = (&'a VerifiedDelta, Option<(ContentHash, Arc<SealedText>)>);

pub(crate) fn sealed_request(_: &Module<'_>, _: Option<Edit<'_>>) -> Option<Request> {
    None
}

impl SealedText {
    pub(crate) fn len(&self) -> usize {
        match *self {}
    }

    pub(crate) fn build(
        _: &Module<'_>,
        request: Request,
        _: (usize, usize),
        _: usize,
    ) -> Result<Self, Refusal> {
        match request {}
    }

    pub(crate) fn map(&self, _: usize, _: usize, _: &mut Overlays) -> std::io::Result<()> {
        match *self {}
    }
}

pub(crate) fn revoke(_: &mut Overlays, _: usize, _: usize, _: usize) -> bool {
    true
}

#[cfg(test)]
pub(crate) fn same_object(a: &SealedText, _: &SealedText, _: usize) -> bool {
    match *a {}
}
