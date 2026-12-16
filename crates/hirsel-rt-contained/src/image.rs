use super::*;
use hirsel_rt_kernel::code::CodePin;
use std::sync::RwLock;

fn identity() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .unwrap_or_else(|_| hirsel_rt_kernel::run_stop::stop_static(b"HostHandles"))
}

pub(super) struct Image {
    generation: u64,
    pub prepared: InstancePre<State>,
    pub allocator: Option<allocator::Policy>,
}

impl Image {
    pub fn instance(&self) -> InstanceKey {
        InstanceKey {
            id: identity(),
            generation: self.generation,
        }
    }

    #[cfg(test)]
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }
}

type PinnedKey = (
    &'static [u8],
    Vec<imports::Binding>,
    Option<allocator::Policy>,
);

type DescriptorKey = (usize, Option<allocator::Policy>);

#[derive(Default)]
struct PinnedCache {
    by_descriptor: HashMap<DescriptorKey, Arc<Image>>,
    by_content: HashMap<PinnedKey, Arc<Image>>,
    #[cfg(test)]
    semantic_lookups: u64,
}

pub(super) struct RunEngine {
    slots: Arc<slots::Creator>,
    stack: usize,
    pinned: RwLock<PinnedCache>,
}

impl RunEngine {
    /// # Safety
    /// The task pins its foreign run through the returned borrow.
    #[expect(
        clippy::unwrap_used,
        reason = "only this provider installs the run engine"
    )]
    pub unsafe fn of<'a>(context: *mut Context) -> &'a Self {
        // SAFETY: the task pins its foreign run through this entry.
        unsafe {
            let run = &*(*context).foreign.cast::<Run>();
            run.engine
                .get_or_init(|| {
                    let root = (*context)
                        .run
                        .as_ref()
                        .map_or((*context).root_limit, |config| config.root_limit);
                    Box::new(Self {
                        slots: Arc::new(slots::Creator(Arc::new(slots::Slots::new(root)))),
                        stack: run.wasm_stack,
                        pinned: RwLock::default(),
                    })
                })
                .downcast_ref()
                .unwrap()
        }
    }

    /// # Safety
    /// The image owns the immutable, executable precompiler output until
    /// Wasmtime releases its last reference to the code-memory handler.
    pub unsafe fn prepare(
        &self,
        artifact: &[u8],
        module: &ModuleV4,
        pin: CodePin,
        allocator: Option<allocator::Policy>,
    ) -> Result<Image, Error> {
        let engine = hirsel_rt_kernel::fiber::with_chained_fault_installer(|| {
            ImageEngine::new(
                self.slots.clone(),
                self.slots.clone(),
                hirsel_core_ids::foreign_settings::FIBER_BYTES as usize,
                self.stack,
                pin,
            )
        })
        .unwrap_or_else(|err| hirsel_rt_kernel::run_stop::raise(err.into()))?;
        // SAFETY: the pin is now owned by the engine's code-memory handler.
        let loaded = unsafe { engine.load(artifact) }?;
        let mut linker = Linker::new(engine.engine());
        imports::bind(&mut linker, module.rows(), allocator.map(|a| a.slot))?;
        Ok(Image {
            generation: identity(),
            allocator,
            prepared: linker.instantiate_pre(&loaded)?,
        })
    }

    #[cfg(test)]
    pub(super) fn semantic_lookups(&self) -> u64 {
        self.pinned
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .semantic_lookups
    }

    pub unsafe fn pinned(
        &self,
        module: &'static ModuleV4,
        allocator: Option<allocator::Policy>,
    ) -> Result<&Image, Error> {
        let descriptor = (std::ptr::from_ref(module).addr(), allocator);
        {
            let cache = self
                .pinned
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(image) = cache.by_descriptor.get(&descriptor) {
                // SAFETY: this append-only cache never removes or replaces an Arc.
                // Rehashing moves only the Arc, and a borrowed image leaves no owner
                // on a task stack that may be abandoned without running local drops.
                return Ok(unsafe { &*Arc::as_ptr(image) });
            }
        }
        let mut cache = self
            .pinned
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(image) = cache.by_descriptor.get(&descriptor) {
            // SAFETY: as above.
            return Ok(unsafe { &*Arc::as_ptr(image) });
        }
        #[cfg(test)]
        {
            cache.semantic_lookups += 1;
        }
        // SAFETY: only static descriptors reach this cache. Replaceable
        // images own their InstancePre directly, outside the run cache.
        let artifact = unsafe { std::slice::from_raw_parts(module.base.artifact, module.base.len) };
        let key = (
            artifact,
            module.rows().iter().map(imports::Row::binding).collect(),
            allocator,
        );
        use std::collections::hash_map::Entry;
        let image = match cache.by_content.entry(key) {
            Entry::Occupied(entry) => Arc::clone(entry.get()),
            // SAFETY: the executable pins its own code for the entire run.
            Entry::Vacant(entry) => Arc::clone(entry.insert(Arc::new(unsafe {
                self.prepare(artifact, module, CodePin::empty(), allocator)
            }?))),
        };
        let slot = cache.by_descriptor.entry(descriptor).or_insert(image);
        // SAFETY: this append-only cache never removes or replaces an Arc.
        // Rehashing moves only the Arc, and a borrowed image leaves no owner
        // on a task stack that may be abandoned without running local drops.
        Ok(unsafe { &*Arc::as_ptr(slot) })
    }
}
