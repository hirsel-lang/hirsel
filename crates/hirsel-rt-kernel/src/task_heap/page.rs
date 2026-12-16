use super::*;

/// Nonzero slab offsets, newest in the low 16 bits. The oldest slot of
/// each group holds the preceding group, so only it needs a payload access.
#[derive(Default)]
pub(super) struct FreeSlots(usize);

const _: () = assert!(SLAB == 1 << u16::BITS);

impl FreeSlots {
    #[inline(always)]
    pub(super) fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// # Safety
    /// The custodian owns this free slab slot and its list.
    #[inline(always)]
    pub(super) unsafe fn push(&mut self, slot: NonNull<u8>) {
        let offset = slot.addr().get() & (SLAB - 1);
        if self.is_empty() || self.0 >> (usize::BITS - u16::BITS) != 0 {
            #[cfg(feature = "memcheck")]
            allocation_check::link_access(slot, true);
            // SAFETY: every slab payload reserves at least one aligned word.
            unsafe { slot.cast::<usize>().write(self.0) };
            #[cfg(feature = "memcheck")]
            allocation_check::link_access(slot, false);
            self.0 = offset;
        } else {
            self.0 = (self.0 << u16::BITS) | offset;
        }
    }

    /// # Safety
    /// The custodian owns this nonempty list in the slab at `page`.
    #[inline(always)]
    pub(super) unsafe fn pop(&mut self, page: PagePointer) -> NonNull<u8> {
        // SAFETY: the aligned descriptor shares the slot's mapping. Only
        // offsets of free slots in this slab enter the list.
        let slot = unsafe { page.cast::<u8>().add(self.0 & (SLAB - 1)) };
        self.0 >>= u16::BITS;
        if self.is_empty() {
            #[cfg(feature = "memcheck")]
            allocation_check::link_access(slot, true);
            // SAFETY: push initialized this group's oldest slot with the prior group.
            self.0 = unsafe { slot.cast::<usize>().read() };
            #[cfg(feature = "memcheck")]
            allocation_check::link_access(slot, false);
        }
        slot
    }
}

impl Page {
    pub(super) fn new(
        heap: &Arc<Heap>,
        class: Class,
        dedicated_payer: Option<Payer>,
    ) -> PagePointer {
        if returns::orphaned_pending() {
            returns::purge();
        }
        let slab = class.fits_slab();
        let (backing, start) = if slab {
            let (allocation, start) = slabs::allocate_slab(heap.shard);
            (Backing::Slab(allocation), start)
        } else {
            let headroom = if own_prefix(class.kind) == 0 { 0 } else { SLAB };
            // SAFETY: a dedicated class has a positive stride and its payload
            // starts after either zero or one slab of headroom.
            let (extent, start) = unsafe {
                slabs::Extent::allocate(heap.shard, class.stride, class.align.max(SLAB), headroom)
            };
            (Backing::Dedicated(extent), start)
        };
        Self::with_backing(heap, class, dedicated_payer, backing, start)
    }

    pub(super) unsafe fn destroy(page: PagePointer) {
        // SAFETY: the caller owns the unreachable page.
        unsafe { Self::destroy_with(page, false) };
    }

    pub(super) unsafe fn dispose(page: PagePointer) {
        // SAFETY: the caller owns the unreachable page.
        unsafe { Self::destroy_with(page, true) };
    }

    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    unsafe fn destroy_with(page: PagePointer, dispose: bool) {
        // SAFETY: no live slots or queues reference this page. Move its fields
        // out before dropping the owner and unmapping the payload.
        let page = unsafe {
            let first = (*page.as_ref().slots.get()).first;
            if first.addr().get() & (SLAB - 1) == 0 {
                dedicated_index(first)
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .as_mut()
                    .and_then(|index| index.remove(&first.addr().get()));
                *Box::from_raw(page.as_ptr())
            } else {
                page.as_ptr().read()
            }
        };
        if dispose {
            match page.backing {
                Backing::Slab(slab) => {
                    if let Some(memory) = crate::extent::stock() {
                        memory.dispose_slab(slab);
                    } else {
                        slab.dispose().unwrap_or_else(|_| {
                            crate::run_stop::raise(crate::run_stop::Stop::from_static(
                                b"HostMemory",
                            ))
                        });
                    }
                }
                #[expect(clippy::unreachable, reason = "only slabs are disposed here")]
                _ => unreachable!("only slabs are disposed here"),
            }
        } else if let Some(memory) = crate::extent::stock() {
            page.backing.return_to(memory.as_ref());
        } else {
            drop(page.backing);
        }
        drop(page.heap);
    }

    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    pub(super) fn with_backing(
        heap: &Arc<Heap>,
        class: Class,
        dedicated_payer: Option<Payer>,
        backing: Backing,
        start: NonNull<u8>,
    ) -> PagePointer {
        let slab = class.fits_slab();
        let data = Self {
            slots: Self::slots(start, class).into(),
            class: class.into(),
            payer_delta: (class.payer_offset as usize).into(),
            heap: Arc::clone(heap),
            spread: Spread::default().into(),
            dedicated_payer: dedicated_payer
                .map_or_else(MaybeUninit::uninit, MaybeUninit::new)
                .into(),
            backing,
            returned: CachePadded(Inbox::new()),
        };
        if slab {
            let page: PagePointer = start.cast();
            // SAFETY: the start of a new slab has room for its aligned descriptor.
            unsafe { page.as_ptr().write(data) };
            page
        } else {
            let page = NonNull::from(Box::leak(Box::new(data)));
            // SAFETY: the boxed descriptor has a stable address and has
            // yet to publish the mapping's sole payload.
            unsafe {
                let header = page.as_ref();
                let payer_address = header.dedicated_payer.get().addr();
                header
                    .payer_delta
                    .get()
                    .write(payer_address.wrapping_sub(start.addr().get()));
            }
            dedicated_index(start)
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_or_insert_with(|| {
                    HashMap::with_hasher(foldhash::fast::FixedState::with_seed(0))
                })
                .insert(start.addr().get(), IndexedPage(page));
            page
        }
    }
    pub(super) fn slots(start: NonNull<u8>, class: Class) -> Slots {
        let (first, limit) = if class.fits_slab() {
            let offset = (size_of::<Self>() + class.offset()).next_multiple_of(class.align);
            // SAFETY: size class guarantees at least one slot in the mapping.
            (
                unsafe { start.add(offset) },
                (SLAB - offset + class.offset()) / class.stride,
            )
        } else {
            (start, 1)
        };
        Slots {
            first,
            limit,
            bump: 0,
            live: 0,
            free: FreeSlots::default(),
            discarded: 0,
            take_watch: 0,
            watch: 1,
            #[cfg(feature = "memcheck")]
            checked_bytes: 0,
            head: false,
            previous: None,
            next: None,
        }
    }

    #[inline(never)]
    pub(super) unsafe fn reuse(page: PagePointer, class: Class, dedicated_payer: Option<Payer>) {
        // SAFETY: the caller owns the empty page and verified it fits.
        unsafe {
            let header = page.as_ref();
            if let Some(payer) = dedicated_payer {
                header.dedicated_payer.get().write(MaybeUninit::new(payer));
            } else {
                header.payer_delta.get().write(class.payer_offset as usize);
            }
            header.class.get().write(class);
            let slots = page.as_ref().slots.get();
            let start = if class.slab {
                page.cast()
            } else {
                (*slots).first
            };
            slots.write(Self::slots(start, class));
        }
    }
    /// # Safety
    /// The custodian owns the page's list state.
    pub(super) unsafe fn set_head(page: PagePointer, head: bool) {
        // SAFETY: only the custodian accesses these fields while open.
        unsafe {
            (*page.as_ref().slots.get()).head = head;
        }
    }
}

impl Heap {
    /// Extend `page`'s empty free list, then take its head. A miss of the
    /// inline path, called last with the page's own class so the hit
    /// neither saves registers nor spills its class.
    /// # Safety
    /// As [`Self::take`], with the exclusive heap custody held as `state`.
    #[cold]
    #[inline(never)]
    pub(super) unsafe fn extend_take(
        mut state: Local<'_>,
        page: PagePointer,
        payer: Payer,
        bytes: usize,
    ) -> NonNull<u8> {
        // SAFETY: the caller's contract; the live page keeps its key.
        unsafe {
            let class = Page::class(page);
            let heap = state.0;
            let pages = state.private_pages();
            release::extend(page, class);
            let pointer = Self::take(pages, page, payer, class, bytes);
            finish_allocation(heap, pointer, class)
        }
    }

    /// # Safety
    /// The caller owns the heap and the page has a free slab slot or an unused dedicated slot.
    #[inline(always)]
    pub(super) unsafe fn take(
        pages: &mut State,
        page: PagePointer,
        payer: Payer,
        class: Class,
        bytes: usize,
    ) -> NonNull<u8> {
        // SAFETY: the caller owns the page's slots.
        unsafe {
            let slots = &mut *page.as_ref().slots.get();
            let pointer = if class.slab {
                let free = slots.free.pop(page);
                Page::payer_tag(free, class.payer_offset).write(payer);
                free
            } else {
                // A dedicated page has one slot. Its descriptor holds the
                // address and payer without faulting in the payload.
                slots.bump = 1;
                slots.first
            };
            slots.live += 1;
            let recheck = slots.live == usize::from(slots.take_watch);
            #[cfg(feature = "memcheck")]
            {
                slots.checked_bytes = bytes;
                allocation_check::allocated(pointer, bytes, class.kind);
            }
            #[cfg(not(feature = "memcheck"))]
            let _ = bytes;
            if recheck {
                release::refresh(pages, page);
            }
            pointer
        }
    }
}
