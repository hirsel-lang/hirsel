//! The intrusive list of a task's open step scopes: each lexical scope's
//! record lives in the slot its native frame reserves.
use super::Bound;
use hirsel_core_layout::steps::{BOUND_SLOT_ALIGN, BOUND_SLOT_BYTES};

/// A lexical scope's record, written into the slot its native frame reserves
/// (`hirsel_core_layout::steps`) and linked on the task's context until the
/// scope's leave or catch row unlinks it.
pub struct BoundNode {
    bound: Bound,
    below: *mut BoundNode,
}

const _: () = assert!(
    std::mem::size_of::<BoundNode>() as u64 <= BOUND_SLOT_BYTES
        && std::mem::align_of::<BoundNode>() as u64 <= BOUND_SLOT_ALIGN
);

/// A host caller's frame slot for one lexical scope: the storage a compiled
/// frame reserves for a `bound steps` row.
#[repr(C, align(8))]
pub struct Slot([std::mem::MaybeUninit<u8>; BOUND_SLOT_BYTES as usize]);

const _: () = assert!(std::mem::align_of::<Slot>() as u64 == BOUND_SLOT_ALIGN);

impl Slot {
    pub const fn new() -> Self {
        Self([std::mem::MaybeUninit::uninit(); BOUND_SLOT_BYTES as usize])
    }

    pub fn get(&mut self) -> *mut u8 {
        self.0.as_mut_ptr().cast()
    }
}

impl Default for Slot {
    fn default() -> Self {
        Self::new()
    }
}

/// A task's open step scopes, innermost first: the lexical scopes linked
/// through their frames' slots, above at most one task-level bound (the
/// account a spawned task shares, a helper's grant, a flow stage's copy),
/// which lives here. Opening a scope never allocates.
///
/// Linked records live on the task's stack: whoever abandons that stack
/// settles them first ([`super::abandon`]). Dropping the list never reads them.
pub struct Bounds {
    pub(super) top: *mut BoundNode,
    base: Option<Bound>,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            top: std::ptr::null_mut(),
            base: None,
        }
    }
}

impl Bounds {
    pub fn is_empty(&self) -> bool {
        self.top.is_null() && self.base.is_none()
    }

    /// Innermost first.
    pub fn iter(&self) -> impl Iterator<Item = &Bound> {
        let mut node = self.top;
        std::iter::from_fn(move || {
            // SAFETY: a linked record is live in its open scope's frame.
            let current = unsafe { node.as_ref()? };
            node = current.below;
            Some(&current.bound)
        })
        .chain(self.base.as_ref())
    }

    pub fn last(&self) -> Option<&Bound> {
        // SAFETY: a linked record is live in its open scope's frame.
        match unsafe { self.top.as_ref() } {
            Some(node) => Some(&node.bound),
            None => self.base.as_ref(),
        }
    }

    pub fn last_mut(&mut self) -> Option<&mut Bound> {
        // SAFETY: a linked record is live in its open scope's frame.
        match unsafe { self.top.as_mut() } {
            Some(node) => Some(&mut node.bound),
            None => self.base.as_mut(),
        }
    }

    /// The `depth`th scope from the innermost.
    pub(super) fn nth_mut(&mut self, mut depth: usize) -> Option<&mut Bound> {
        let mut node = self.top;
        // SAFETY: a linked record is live in its open scope's frame.
        while let Some(current) = unsafe { node.as_mut() } {
            if depth == 0 {
                return Some(&mut current.bound);
            }
            depth -= 1;
            node = current.below;
        }
        if depth == 0 { self.base.as_mut() } else { None }
    }

    /// Open a scope: in its frame's slot, or as the task-level bound when
    /// `slot` is null.
    ///
    /// # Safety
    /// A non-null `slot` is writable, `BOUND_SLOT_BYTES` long, aligned to
    /// `BOUND_SLOT_ALIGN`, holds no linked record, and stays live until the
    /// scope closes or the stack is abandoned.
    #[inline]
    pub(super) unsafe fn push(&mut self, bound: Bound, slot: *mut u8) {
        if slot.is_null() {
            debug_assert!(self.is_empty(), "a task-level bound is the outermost");
            self.base = Some(bound);
            return;
        }
        let node = slot.cast::<BoundNode>();
        debug_assert!(node.is_aligned());
        // SAFETY: the caller's frame provides the slot.
        unsafe {
            node.write(BoundNode {
                bound,
                below: self.top,
            })
        };
        self.top = node;
    }

    pub fn pop(&mut self) -> Option<Bound> {
        if self.top.is_null() {
            return self.base.take();
        }
        let node = self.top;
        // SAFETY: the linked record is live; unlinking moves its bound out once.
        unsafe {
            self.top = (*node).below;
            Some(std::ptr::read(&raw const (*node).bound))
        }
    }

    pub(super) fn assert_flat(&self) {
        assert!(
            self.top.is_null(),
            "task ended with an unclosed lexical step scope"
        );
    }

    pub(super) fn close_base(&mut self) {
        if let Some(bound) = self.base.take() {
            bound.close(0, None);
        }
    }

    /// Close the only open scope when it is an unpublished one, which owns
    /// nothing to release; false, with nothing changed, otherwise.
    pub(super) fn pop_only_inline(&mut self) -> bool {
        // SAFETY: a linked record is live in its open scope's frame.
        let only = match unsafe { self.top.as_ref() } {
            Some(node) => node.below.is_null() && self.base.is_none(),
            None => true,
        };
        if !(only && matches!(self.last(), Some(Bound::Inline { .. }))) {
            return false;
        }
        if self.top.is_null() {
            self.base = None;
        } else {
            self.top = std::ptr::null_mut();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Slot;
    use crate::{context, steps};

    #[test]
    #[should_panic(expected = "task ended with an unclosed lexical step scope")]
    fn end_refuses_an_unclosed_lexical_step_scope() {
        let mut ctx = context::new(1 << 16);
        let mut slot = Slot::new();
        // SAFETY: `ctx` is exclusively owned and `slot` stays live across `end`.
        unsafe {
            assert!(steps::hirsel_core_step_enter(&mut ctx, slot.get(), 10));
        }
        steps::end(&mut ctx);
    }
}
