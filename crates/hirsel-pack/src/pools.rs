use crate::code::{Config, Loader, Refusal};
use crate::runtime;
use hirsel_mod::Mask;
use hirsel_rt_kernel::cause_data::CauseData;
use hirsel_rt_kernel::fiber::ArmError;

pub(crate) fn config(
    row: fn(u32) -> Option<usize>,
    policy: u64,
    mask: Mask,
    band_bytes: usize,
    installed_bytes: u64,
    retired_bytes: u64,
) -> Config {
    Config {
        abi: hirsel_mod::abi(),
        policy,
        mask,
        band_bytes,
        installed_bytes,
        retired_bytes,
        batch: Config::BATCH,
        row: Box::new(row),
        prelinked: &[],
        cause_data: Some(CauseData::new),
    }
}

#[derive(Debug)]
pub enum Refused {
    Loader(Refusal),
    Signals(ArmError),
}

/// The loader a band was registered with.
///
/// # Safety
/// `band` is one [`start`] registered. The runtime has no others: this crate is the
/// join, and a host that links it registers bands through `start` alone.
pub(crate) unsafe fn loader_of(band: &hirsel_rt_kernel::code::Band) -> &'static Loader {
    // SAFETY: `start` leaked the loader it registered.
    unsafe { &*band.loader.cast::<Loader>() }
}

pub(crate) fn pool(handle: u64) -> Option<&'static Loader> {
    hirsel_rt_kernel::code::pools()
        .find(|(issued, _)| *issued == handle)
        // SAFETY: a registered band is one of `start`'s.
        .map(|(_, band)| unsafe { loader_of(band) })
}

pub fn loader_handle(loader: &Loader) -> Option<u64> {
    hirsel_rt_kernel::code::pools()
        // SAFETY: a registered band is one of `start`'s.
        .find(|(_, band)| unsafe { loader_of(band) }.same_pool(loader))
        .map(|(handle, _)| handle)
}

pub fn start(config: Config) -> Result<&'static Loader, Refused> {
    let loader: &'static Loader =
        Box::leak(Box::new(Loader::new(config).map_err(Refused::Loader)?));
    register(loader, false)?;
    Ok(loader)
}

pub(super) fn register(loader: &'static Loader, serving: bool) -> Result<(), Refused> {
    let (low, high) = loader.text_band();
    let (data_low, data_high) = loader.data_band();
    runtime::install_ops();
    hirsel_rt_kernel::code::register(
        Box::leak(Box::new(hirsel_rt_kernel::code::Band {
            serving,
            low,
            high,
            data_low,
            data_high,
            loader: std::ptr::from_ref(loader).cast(),
            resolve,
            resolve_literal,
            pin: runtime::pin,
            bind: runtime::bind,
            prelinked_bind: runtime::prelinked_bind,
        })),
        hirsel_rt_kernel::fiber::arm_code,
    )
    .map_err(Refused::Signals)?;
    Ok(())
}

/// The loader's PC lookup in the shape the runtime calls.
///
/// # Safety
/// `loader` is the loader of the band this was registered with.
unsafe fn resolve(loader: *const (), pc: usize) -> Option<hirsel_rt_kernel::code::Hit> {
    // SAFETY: the caller passes the loader `start` registered, which is never dropped.
    unsafe { &*loader.cast::<Loader>() }.resolve(pc)
}

/// The loader's lock-free data-band literal lookup in the shape the runtime calls.
///
/// # Safety
/// `loader` is the loader of the band this was registered with.
unsafe fn resolve_literal(
    loader: *const (),
    ptr: usize,
    len: usize,
) -> Option<hirsel_rt_kernel::code::LiteralOwner> {
    // SAFETY: the caller passes the loader `start` registered, which is never dropped.
    let (owner, relocated) = unsafe { &*loader.cast::<Loader>() }.resolve_literal(ptr, len)?;
    Some(hirsel_rt_kernel::code::LiteralOwner {
        owner: owner.into_raw(),
        relocated: std::ptr::with_exposed_provenance(relocated),
    })
}
