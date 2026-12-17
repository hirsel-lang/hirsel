use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::ptr::{self, NonNull};

const CAPACITY: u8 = 28;

struct Block {
    base: NonNull<u8>,
    layout: Layout,
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: the unique ledger entry owns this provider allocation.
        unsafe { dealloc(self.base.as_ptr(), self.layout) }
    }
}

pub(super) struct Ledger {
    blocks: [Option<Block>; 64],
    remaining: usize,
    pub(super) fault: bool,
}

impl Ledger {
    pub(super) fn new(remaining: usize) -> Self {
        Self {
            blocks: [const { None }; 64],
            remaining,
            fault: false,
        }
    }

    pub(super) fn empty(&self) -> bool {
        self.blocks.iter().all(Option::is_none)
    }

    pub(super) fn token(&self) -> *mut u8 {
        self.blocks[0]
            .as_ref()
            .map_or(ptr::null_mut(), |block| block.base.as_ptr())
    }

    fn allocate(&mut self, bytes: usize, align: usize) -> Option<NonNull<u8>> {
        if self.fault || bytes == 0 || align != 8 || bytes > self.remaining {
            return None;
        }
        let layout = Layout::from_size_align(bytes, align).ok()?;
        let extent = layout.pad_to_align().size();
        let slot = self.blocks.iter_mut().find(|block| block.is_none())?;
        self.remaining = self.remaining.checked_sub(extent)?;
        // SAFETY: a nonzero checked layout, recorded until release or owner teardown.
        let Some(base) = NonNull::new(unsafe { alloc_zeroed(layout) }) else {
            self.remaining += extent;
            return None;
        };
        *slot = Some(Block { base, layout });
        Some(base)
    }
}

/// Every successful result is a fresh block whose `bytes` bytes are zero, even when it
/// reuses a freed extent. The component relies on this guarantee.
#[unsafe(no_mangle)]
unsafe extern "C" fn hirsel_release_zstd_alloc(
    owner: *mut Ledger,
    bytes: u64,
    align: u64,
    out: *mut *mut u8,
) -> u8 {
    // SAFETY: the sealed entry borrows one live ledger and a writable result slot.
    unsafe {
        let block = (*owner).allocate(bytes as usize, align as usize);
        out.write(block.map_or(ptr::null_mut(), NonNull::as_ptr));
        if block.is_some() { 0 } else { CAPACITY }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hirsel_release_zstd_free(
    owner: *mut Ledger,
    base: *mut u8,
    bytes: u64,
    align: u64,
) {
    // SAFETY: the same exclusive owner borrow as for allocation.
    let ledger = unsafe { &mut *owner };
    for slot in &mut ledger.blocks {
        if let Some(block) = slot
            && block.base.as_ptr() == base
            && block.layout.size() == bytes as usize
            && block.layout.align() == align as usize
        {
            ledger.remaining += block.layout.pad_to_align().size();
            *slot = None;
            return;
        }
    }
    ledger.fault = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Read};
    use std::os::fd::AsRawFd;

    #[test]
    fn provider_returns_zeroed_bytes_after_free() {
        const BYTES: usize = 256;
        const ALIGN: u64 = 8;

        let (mut reader, writer) = io::pipe().unwrap();
        let mut owner = Ledger::new(BYTES);
        let mut base = ptr::null_mut();
        // SAFETY: the owner and result slot are live, and each successful block spans BYTES.
        unsafe {
            assert_eq!(
                hirsel_release_zstd_alloc(&mut owner, BYTES as u64, ALIGN, &mut base),
                0
            );
            assert!(!base.is_null());
            ptr::write_bytes(base, 0xA5, BYTES);
            std::hint::black_box(base);
            hirsel_release_zstd_free(&mut owner, base, BYTES as u64, ALIGN);
            assert_eq!(
                hirsel_release_zstd_alloc(&mut owner, BYTES as u64, ALIGN, &mut base),
                0
            );
            assert!(!base.is_null());

            // Let the kernel copy the bytes so a broken provider does not cause a Rust read
            // of uninitialized memory.
            assert_eq!(
                libc::write(writer.as_raw_fd(), base.cast(), BYTES),
                BYTES as isize
            );
        }
        let mut bytes = [0; BYTES];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes.into_iter().find(|&byte| byte != 0), None);
    }

    #[test]
    fn charge_padding_before_allocating_and_reject_a_one_byte_short_limit() {
        let mut owner = Ledger::new(15);
        assert!(owner.allocate(9, 8).is_none());
        assert!(owner.empty());
        assert_eq!(owner.remaining, 15);
        let mut owner = Ledger::new(16);
        let base = owner.allocate(9, 8).unwrap();
        assert_eq!(owner.remaining, 0);
        // SAFETY: this is the live allocation with its original size and alignment.
        unsafe { hirsel_release_zstd_free(&mut owner, base.as_ptr(), 9, 8) };
        assert_eq!(owner.remaining, 16);
        assert!(owner.empty());
    }

    #[test]
    fn provider_refunds_exact_extents_and_reclaims_partial_allocations() {
        let mut owner = Ledger::new(24);
        assert!(owner.empty());
        let mut first = ptr::null_mut();
        let mut second = ptr::null_mut();
        // SAFETY: all slots and owner are live and exclusively borrowed.
        unsafe {
            assert_eq!(hirsel_release_zstd_alloc(&mut owner, 16, 8, &mut first), 0);
            assert!(!first.is_null());
            assert_eq!(
                hirsel_release_zstd_alloc(&mut owner, 9, 8, &mut second),
                CAPACITY
            );
            assert!(second.is_null());
            assert_eq!(hirsel_release_zstd_alloc(&mut owner, 8, 8, &mut second), 0);
            assert_eq!(owner.remaining, 0);
            hirsel_release_zstd_free(&mut owner, second, 8, 8);
            assert_eq!(owner.remaining, 8);
            hirsel_release_zstd_free(&mut owner, first, 8, 8);
            assert!(owner.fault);
            assert_eq!(owner.remaining, 8);
            assert_eq!(owner.token(), first);
            assert_eq!(
                hirsel_release_zstd_alloc(&mut owner, 1, 8, &mut second),
                CAPACITY
            );
            assert!(second.is_null());
        }
    }
}
