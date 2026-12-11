//! Internal MEM-4 construction protocol for engine implementations.
//! Frames and admitted storage do not appear in the CoreIR instruction set.

mod recipe;
pub use recipe::StreamLayout;

use hirsel_core_layout::{Body, Field, FieldTy, Scalar, Width, charge};

const HEAD: u64 = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Overflow,
    Bounds,
    InvalidLayout,
    InvalidTransition,
    InvalidValue,
    Interrupted,
}

#[derive(Debug, Eq, PartialEq)]
pub enum BuildError<E> {
    Construction(Error),
    Admission(E),
}

/// Engine-side region storage. The adapter binds an allocation to its original
/// payer on admission. Offsets passed to it include the physical blob header.
pub trait Region {
    type Block;
    type Frozen;
    type AdmissionError;

    /// An overflowing request is refused with the saturated requested charge,
    /// before touching the region or its payer.
    fn admit(
        &self,
        size: u64,
        charge: u64,
        overflow: bool,
    ) -> Result<Self::Block, Self::AdmissionError>;
    fn write(&self, block: &mut Self::Block, at: u64, bytes: &[u8]);
    fn read(&self, block: &Self::Block, at: u64, bytes: &mut [u8]);
    fn freeze(&self, block: Self::Block, used_size: u64) -> Self::Frozen;
    fn trim(&self, block: &Self::Frozen, previous: u64, charge: u64);
    fn checkpoint(&self) -> Result<(), Error>;
}

/// Public receipt bits. Only a privately finished invocation can authorize them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Child {
    pub id: u64,
    pub offset: u64,
}

/// A successfully constructed blob and its original region charge.
pub struct Builder<'r, R: Region> {
    region: &'r R,
    frozen: R::Frozen,
    previous: u64,
    charge: u64,
}

impl<R: Region> Builder<'_, R> {
    pub fn finish(self) -> R::Frozen {
        self.frozen
    }

    pub fn finish_trim(self) -> R::Frozen {
        self.region.trim(&self.frozen, self.previous, self.charge);
        self.frozen
    }
}

pub fn build<'r, R: Region>(
    layout: &StreamLayout<'_>,
    region: &'r R,
    id: u64,
    capacity: u64,
    callback: impl FnOnce(Frame<'_, '_, R>) -> Result<Child, Error>,
) -> Result<Builder<'r, R>, BuildError<R::AdmissionError>> {
    if capacity > layout.width.max_blob() {
        return Err(BuildError::Construction(Error::Overflow));
    }
    let (size, previous, overflow) = if capacity <= u64::MAX - HEAD - charge::ROUND_MASK {
        (
            HEAD + capacity,
            charge::round8(capacity).expect("capacity fits"),
            false,
        )
    } else {
        (u64::MAX, u64::MAX, true)
    };
    let block = region
        .admit(size, previous, overflow)
        .map_err(BuildError::Admission)?;
    let mut root = Root {
        layout,
        region,
        block,
        capacity,
        used: 0,
        id,
        error: None,
    };
    root.invoke(&layout.root, callback)
        .map_err(BuildError::Construction)?;
    let used = root.used;
    region.write(&mut root.block, 0, &used.to_le_bytes());
    region.write(&mut root.block, 8, &layout.width.bytes().to_le_bytes());
    Ok(Builder {
        region,
        frozen: region.freeze(root.block, HEAD + used),
        previous,
        charge: charge::round8(used).expect("used fits admitted charge"),
    })
}

struct Root<'r, R: Region> {
    layout: &'r StreamLayout<'r>,
    region: &'r R,
    block: R::Block,
    capacity: u64,
    used: u64,
    id: u64,
    error: Option<Error>,
}

impl<R: Region> Root<'_, R> {
    fn invoke(
        &mut self,
        ty: &FieldTy,
        callback: impl FnOnce(Frame<'_, '_, R>) -> Result<Child, Error>,
    ) -> Result<(), Error> {
        let start = self.used;
        let opened = match ty {
            FieldTy::Text => self.reserve(self.width().bytes()).map(|_| Phase::Text),
            FieldTy::SeqSpan(_) | FieldTy::IndexedSpan(_) => {
                self.reserve(2 * self.width().bytes()).map(|_| {
                    Phase::Sequence(Sequence {
                        first: self.used,
                        count: 0,
                        end: self.used,
                        last: None,
                    })
                })
            }
            FieldTy::Inline(t) => match &self.layout.shapes[t.index()].body {
                Body::Record(_) => Ok(Phase::Fields { case: 0, next: 0 }),
                Body::Variant(_) => Ok(Phase::Select),
            },
            _ => Ok(Phase::Empty),
        };
        let result = opened.and_then(|opened| {
            let mut phase = opened;
            let returned = callback(Frame {
                root: self,
                ty,
                start,
                phase: &mut phase,
            })?;
            if phase != Phase::Finished
                || returned
                    != (Child {
                        id: self.id,
                        offset: start,
                    })
            {
                return Err(Error::Bounds);
            }
            Ok(())
        });
        self.check(result)
    }

    fn width(&self) -> Width {
        self.layout.width
    }

    fn reserve(&mut self, len: u64) -> Result<u64, Error> {
        let at = self.used;
        // An admitted capacity fits W and leaves room for HEAD. This subtraction
        // avoids overflowing on an arbitrarily large length.
        if len > self.capacity - at {
            return Err(Error::Overflow);
        }
        self.used += len;
        Ok(at)
    }

    fn write(&mut self, at: u64, bytes: &[u8]) {
        self.region.write(&mut self.block, HEAD + at, bytes);
    }

    fn word(&mut self, at: u64, size: u64, bits: u64) {
        self.write(at, &bits.to_le_bytes()[..size as usize]);
    }

    fn read_word(&self, at: u64, size: u64) -> u64 {
        let mut word = [0; 8];
        self.region
            .read(&self.block, HEAD + at, &mut word[..size as usize]);
        u64::from_le_bytes(word)
    }

    fn check(&mut self, result: Result<(), Error>) -> Result<(), Error> {
        if let Err(e) = result {
            self.error.get_or_insert(e);
        }
        self.error.map_or(Ok(()), Err)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Empty,
    Select,
    Fields { case: usize, next: usize },
    Text,
    Sequence(Sequence),
    Suspended,
    Initialized,
    Finished,
}

#[derive(Clone, Copy, PartialEq)]
struct Sequence {
    first: u64,
    count: u64,
    end: u64,
    last: Option<u64>,
}

/// An exclusive, scoped capability for one invocation. The parent phase and
/// receipt stay in the caller's stack frame for the duration of a delegation.
pub struct Frame<'a, 'r, R: Region> {
    root: &'a mut Root<'r, R>,
    ty: &'a FieldTy,
    start: u64,
    phase: &'a mut Phase,
}

impl<R: Region> Frame<'_, '_, R> {
    fn transition(
        &mut self,
        f: impl FnOnce(&mut Self, Phase) -> Result<Phase, Error>,
    ) -> Result<(), Error> {
        self.root.check(Ok(()))?;
        let old = std::mem::replace(self.phase, Phase::Suspended);
        let result = f(self, old).map(|phase| *self.phase = phase);
        self.root.check(result)
    }

    pub fn case(&mut self, case: u32) -> Result<(), Error> {
        self.transition(|this, phase| {
            let FieldTy::Inline(t) = this.ty else {
                return Err(Error::InvalidTransition);
            };
            let Body::Variant(cases) = &this.root.layout.shapes[t.index()].body else {
                return Err(Error::InvalidTransition);
            };
            if phase != Phase::Select || case as usize >= cases.len() {
                return Err(Error::InvalidTransition);
            }
            let size = hirsel_core_layout::tag_width(cases.len());
            let at = this.root.reserve(size)?;
            this.root.word(at, size, u64::from(case));
            Ok(Phase::Fields {
                case: case as usize,
                next: 0,
            })
        })
    }

    pub fn scalar(&mut self, scalar: Scalar, bits: u64) -> Result<(), Error> {
        self.transition(|this, phase| {
            if phase != Phase::Empty || *this.ty != FieldTy::Scalar(scalar) {
                return Err(Error::InvalidTransition);
            }
            if !recipe::valid_scalar(scalar, bits) {
                return Err(Error::InvalidValue);
            }
            let at = this.root.reserve(scalar.size())?;
            this.root.word(at, scalar.size(), bits);
            Ok(Phase::Initialized)
        })
    }

    fn fields(&self, case: usize) -> &[Field] {
        let FieldTy::Inline(t) = self.ty else {
            unreachable!("only inline types have a field phase");
        };
        self.root.layout.fields(*t, case)
    }

    pub fn field(
        &mut self,
        field: u32,
        callback: impl FnOnce(Frame<'_, '_, R>) -> Result<Child, Error>,
    ) -> Result<(), Error> {
        self.write_field(field, |root, ty| root.invoke(ty, callback))
    }

    /// A whole inline Text has one fit check for its header and payload.
    pub fn text_field(&mut self, field: u32, bytes: &[u8]) -> Result<(), Error> {
        self.write_field(field, |root, ty| {
            if *ty != FieldTy::Text {
                return Err(Error::InvalidTransition);
            }
            let w = root.width().bytes();
            let len = bytes.len() as u64;
            let at = root.reserve(w.checked_add(len).ok_or(Error::Overflow)?)?;
            std::str::from_utf8(bytes).map_err(|_| Error::InvalidValue)?;
            root.word(at, w, len);
            root.write(at + w, bytes);
            Ok(())
        })
    }

    fn write_field(
        &mut self,
        field: u32,
        write: impl FnOnce(&mut Root<'_, R>, &FieldTy) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.transition(|this, phase| {
            let Phase::Fields { case, next } = phase else {
                return Err(Error::InvalidTransition);
            };
            let FieldTy::Inline(t) = this.ty else {
                unreachable!("only inline types have a field phase");
            };
            let fields = this.root.layout.fields(*t, case);
            let ty = &fields.get(next).ok_or(Error::InvalidTransition)?.ty;
            if field as usize != next {
                return Err(Error::InvalidTransition);
            }
            write(this.root, ty)?;
            Ok(Phase::Fields {
                case,
                next: next + 1,
            })
        })
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.transition(|this, phase| {
            if phase != Phase::Text {
                return Err(Error::InvalidTransition);
            }
            let at = this.root.reserve(bytes.len() as u64)?;
            std::str::from_utf8(bytes).map_err(|_| Error::InvalidValue)?;
            this.root.write(at, bytes);
            Ok(phase)
        })
    }

    /// The caller supplies packed input, validated as exactly count values of
    /// the element type before the destination is initialized.
    pub fn fixed_span(&mut self, count: u64, bytes: &[u8]) -> Result<(), Error> {
        self.transition(|this, phase| {
            let FieldTy::FixedSpan(elem) = this.ty else {
                return Err(Error::InvalidTransition);
            };
            if phase != Phase::Empty {
                return Err(Error::InvalidTransition);
            }
            let width = this.root.width();
            let stride = this
                .root
                .layout
                .fixed_extent(elem)
                .ok_or(Error::InvalidLayout)?;
            let len = count.checked_mul(stride).ok_or(Error::Overflow)?;
            if count > width.max_blob() {
                return Err(Error::Overflow);
            }
            let at = this
                .root
                .reserve(width.bytes().checked_add(len).ok_or(Error::Overflow)?)?;
            if len != bytes.len() as u64 {
                return Err(Error::InvalidValue);
            }
            let mut rest = bytes;
            for _ in 0..count {
                this.root.region.checkpoint()?;
                this.root.layout.validate_packed(elem, &mut rest)?;
            }
            this.root.word(at, width.bytes(), count);
            this.root.write(at + width.bytes(), bytes);
            Ok(Phase::Initialized)
        })
    }

    pub fn append(
        &mut self,
        callback: impl FnOnce(Frame<'_, '_, R>) -> Result<Child, Error>,
    ) -> Result<(), Error> {
        self.transition(|this, phase| {
            let Phase::Sequence(mut seq) = phase else {
                return Err(Error::InvalidTransition);
            };
            let (FieldTy::SeqSpan(elem) | FieldTy::IndexedSpan(elem)) = this.ty else {
                unreachable!("only sequences have a sequence phase");
            };
            if this.root.used != seq.end {
                return Err(Error::InvalidTransition);
            }
            this.root.invoke(elem, callback)?;
            seq.count = seq
                .count
                .checked_add(1)
                .filter(|&n| n <= this.root.width().max_blob())
                .ok_or(Error::Overflow)?;
            seq.last = Some(seq.end);
            seq.end = this.root.used;
            Ok(Phase::Sequence(seq))
        })
    }

    /// Observes the committed count without exposing a locator or the block.
    pub fn completed_count(&self) -> Result<u64, Error> {
        if let Some(error) = self.root.error {
            return Err(error);
        }
        match *self.phase {
            Phase::Sequence(seq) => Ok(seq.count),
            _ => Err(Error::InvalidTransition),
        }
    }

    pub fn finish(mut self) -> Result<Child, Error> {
        self.transition(|this, phase| {
            let w = this.root.width().bytes();
            match phase {
                Phase::Fields { case, next } if next == this.fields(case).len() => {}
                Phase::Text => this
                    .root
                    .word(this.start, w, this.root.used - this.start - w),
                Phase::Sequence(seq) => this.finish_sequence(seq)?,
                Phase::Initialized => {}
                _ => return Err(Error::InvalidTransition),
            }
            Ok(Phase::Finished)
        })?;
        Ok(Child {
            id: self.root.id,
            offset: self.start,
        })
    }

    fn finish_sequence(&mut self, seq: Sequence) -> Result<(), Error> {
        if self.root.used != seq.end {
            return Err(Error::InvalidTransition);
        }
        let w = self.root.width().bytes();
        if let FieldTy::IndexedSpan(elem) = self.ty {
            let len = seq.count.checked_mul(w).ok_or(Error::Overflow)?;
            let table = self.root.reserve(len)?;
            let mut at = seq.first;
            for i in 0..seq.count {
                self.root.region.checkpoint()?;
                self.root.word(table + i * w, w, at - seq.first);
                at = self
                    .root
                    .layout
                    .skip(elem, at, seq.end, &|p, n| self.root.read_word(p, n))?;
            }
            debug_assert_eq!(at, seq.end);
        }
        self.root.word(self.start, w, seq.count);
        self.root.word(self.start + w, w, seq.end - seq.first);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
