//! Owned host files by generational slot.
use super::{BTreeMap, File, Installed};

/// The largest slot generation: keys stay below `DIR_READ_ONLY` (bit 62).
const LAST_GENERATION: u32 = (1 << 30) - 1;

/// One owned carrier's slot. Its key names the slot and the generation that
/// filled it, so a key never reaches a later file stored in the same slot.
struct Slot {
    generation: u32,
    /// Publication order: teardown closes the newest file first.
    seq: u64,
    file: Option<File>,
}

/// Owned files by slot. The key a caller holds is the resolved slot, so a call
/// reads its file by index and generation without searching.
#[derive(Default)]
pub(super) struct Slots {
    slots: Vec<Slot>,
    free: Vec<u32>,
    next_seq: u64,
}

impl Slots {
    fn key(index: u32, generation: u32) -> u64 {
        (u64::from(generation) << 32) | (u64::from(index) + 1)
    }

    fn slot(&self, key: u64) -> Option<usize> {
        let index = usize::try_from((key & u64::from(u32::MAX)).checked_sub(1)?).ok()?;
        let slot = self.slots.get(index)?;
        (slot.file.is_some() && u64::from(slot.generation) == key >> 32).then_some(index)
    }

    pub(super) fn insert(&mut self, file: File) -> Result<u64, hirsel_rt_kernel::run_stop::Stop> {
        self.next_seq += 1;
        let seq = self.next_seq;
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                let index = u32::try_from(self.slots.len())
                    .ok()
                    .filter(|&index| index < u32::MAX)
                    .ok_or_else(|| hirsel_rt_kernel::run_stop::Stop::from_static(b"HostHandles"))?;
                self.slots.push(Slot {
                    generation: 0,
                    seq: 0,
                    file: None,
                });
                index
            }
        };
        let slot = &mut self.slots[index as usize];
        slot.seq = seq;
        slot.file = Some(file);
        Ok(Self::key(index, slot.generation))
    }

    pub(super) fn get(&self, key: u64) -> Option<File> {
        self.slots[self.slot(key)?].file
    }

    #[cfg(feature = "record")]
    pub(super) fn owned(&self) -> impl Iterator<Item = (u64, File)> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.file
                .map(|file| (Self::key(index as u32, slot.generation), file))
        })
    }

    #[cfg(feature = "record")]
    pub(super) fn get_mut(&mut self, key: u64) -> Option<&mut File> {
        let index = self.slot(key)?;
        self.slots[index].file.as_mut()
    }

    pub(super) fn take(&mut self, key: u64) -> Option<File> {
        let index = self.slot(key)?;
        let slot = &mut self.slots[index];
        let file = slot.file.take();
        // A slot whose generations are spent is never refilled, so no key repeats.
        if slot.generation < LAST_GENERATION {
            slot.generation += 1;
            self.free.push(index as u32);
        }
        file
    }

    pub(super) fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.file.is_some()).count()
    }

    /// Every live file, newest first, for teardown.
    pub(super) fn drain_newest_first(&mut self) -> Vec<File> {
        let mut live: Vec<(u64, File)> = self
            .slots
            .iter_mut()
            .filter_map(|slot| Some((slot.seq, slot.file.take()?)))
            .collect();
        live.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        live.into_iter().map(|(_, file)| file).collect()
    }
}

/// A run-local resource map built by its first insert. Only insert names the
/// value destructor, so a run that never holds this kind carries none of it.
pub struct LazyMap<T>(Option<Box<Installed<BTreeMap<u64, T>>>>);

impl<T> Default for LazyMap<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> LazyMap<T> {
    pub(crate) fn get(&self, key: &u64) -> Option<&T> {
        self.0.as_ref()?.get(key)
    }
    pub(crate) fn get_mut(&mut self, key: &u64) -> Option<&mut T> {
        self.0.as_mut()?.get_mut(key)
    }
    #[cfg(feature = "unit-check")]
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|resources| resources.is_empty())
    }
    #[cfg(feature = "unit-check")]
    pub fn contains_key_pub(&self, key: &u64) -> bool {
        self.contains_key(key)
    }
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |resources| resources.len())
    }
    pub(crate) fn contains_key(&self, key: &u64) -> bool {
        self.get(key).is_some()
    }
    pub fn insert(&mut self, key: u64, value: T) -> Option<T> {
        self.0
            .get_or_insert_with(|| Box::new(Installed::new(BTreeMap::new())))
            .insert(key, value)
    }
    pub(crate) fn remove(&mut self, key: &u64) -> Option<T> {
        self.0.as_mut()?.remove(key)
    }
    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }
    #[cfg(feature = "sim-world")]
    pub(crate) fn drain_values(&mut self) -> Vec<T> {
        self.0.take().map_or_else(Vec::new, |mut map| {
            let mut out = Vec::with_capacity(map.len());
            while let Some((_, v)) = map.pop_first() {
                out.push(v);
            }
            out
        })
    }
}

impl super::RunGrants {
    #[cfg(feature = "sim-world")]
    pub(crate) fn set_sim_world(
        &self,
        world: std::sync::Arc<dyn std::any::Any + Send + Sync>,
    ) -> Result<(), std::sync::Arc<dyn std::any::Any + Send + Sync>> {
        self.sim_world.set(world)
    }

    #[cfg(feature = "sim-world")]
    pub fn sim_world(&self) -> Option<&std::sync::Arc<dyn std::any::Any + Send + Sync>> {
        self.sim_world.get()
    }

    #[cfg(feature = "unit-check")]
    pub fn hand_over_for_test(
        &self,
        payer: hirsel_rt_kernel::funding::Payer,
    ) -> hirsel_rt_kernel::funding::charge::HandedOver {
        self.hand_over(payer)
    }
}

#[cfg(feature = "unit-check")]
impl super::Files {
    pub fn insert_tls_write_for_test(&mut self, key: u64) {
        self.tls_writes
            .insert(key, crate::secret::TlsWrite::new(None, Default::default()));
    }

    pub fn with_tls(settings: hirsel_rt_reactor::TlsSettings) -> Self {
        let run = super::RunGrants::default();
        assert!(
            run.tls
                .set(Box::new(crate::os_tls::Cache::for_test(settings)))
                .is_ok()
        );
        Self::with_registry(super::Registry {
            run: std::sync::Arc::new(run),
            ..super::Registry::default()
        })
    }
}
