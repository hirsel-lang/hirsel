use super::*;
use hirsel_rt_kernel::code::CodePin;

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
}

type PinnedKey = (
    &'static [u8],
    Vec<imports::Binding>,
    Option<allocator::Policy>,
);

pub(super) struct RunEngine {
    slots: Arc<slots::Creator>,
    stack: usize,
    pinned: Mutex<HashMap<PinnedKey, Arc<Image>>>,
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
                        pinned: Mutex::default(),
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
        let engine = ImageEngine::new(
            self.slots.clone(),
            self.slots.clone(),
            hirsel_core_ids::foreign_settings::FIBER_BYTES as usize,
            self.stack,
            pin,
        )?;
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

    pub unsafe fn pinned(
        &self,
        module: &'static ModuleV4,
        allocator: Option<allocator::Policy>,
    ) -> Result<&Image, Error> {
        // SAFETY: only static descriptors reach this cache. Replaceable
        // images own their InstancePre directly, outside the run cache.
        let artifact = unsafe { std::slice::from_raw_parts(module.base.artifact, module.base.len) };
        let key = (
            artifact,
            module.rows().iter().map(imports::Row::binding).collect(),
            allocator,
        );
        let mut cache = self
            .pinned
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        use std::collections::hash_map::Entry;
        let image = match cache.entry(key) {
            Entry::Occupied(entry) => entry.into_mut(),
            // SAFETY: the executable pins its own code for the entire run.
            Entry::Vacant(entry) => entry.insert(Arc::new(unsafe {
                self.prepare(artifact, module, CodePin::empty(), allocator)
            }?)),
        };
        // SAFETY: this append-only cache never removes or replaces an Arc.
        // Rehashing moves only the Arc, and a borrowed image leaves no owner
        // on a task stack that may be abandoned without running local drops.
        Ok(unsafe { &*Arc::as_ptr(image) })
    }
}
