//! System trust roots for platforms with a readable root store.
use rustls::RootCertStore;
use std::sync::Arc;

// macOS exercises the verifier in the native laws. Its shipping archive
// uses native roots and must have no imports from the iOS verifier.
#[cfg(any(
    target_os = "ios",
    all(feature = "unit-check", target_vendor = "apple")
))]
mod apple;
#[cfg(any(
    target_os = "ios",
    all(feature = "unit-check", target_vendor = "apple")
))]
pub use apple::evaluate;
const PLATFORM_TLS: bool = cfg!(target_os = "ios");

pub(crate) fn platform_tls() -> bool {
    #[cfg(all(feature = "unit-check", target_vendor = "apple"))]
    if crate::os_tls::platform::test_trust().is_some() {
        return true;
    }
    PLATFORM_TLS
}

// Checked with the actual rustc cfg for the device, simulator and macOS.
#[cfg(all(target_vendor = "apple", target_abi = "sim"))]
const _: () = assert!(PLATFORM_TLS);
#[cfg(all(target_vendor = "apple", target_os = "ios", not(target_abi = "sim")))]
const _: () = assert!(PLATFORM_TLS);
#[cfg(target_os = "macos")]
const _: () = assert!(!PLATFORM_TLS);

#[cfg(not(any(
    target_os = "ios",
    all(feature = "unit-check", target_vendor = "apple")
)))]
pub fn evaluate(
    _: &crate::os_tls::platform::Input,
) -> Result<(), hirsel_rt_kernel::provider::Outcome> {
    Err(crate::net::tls_failure(0, 4))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn system_roots() -> Result<Arc<RootCertStore>, i32> {
    use rustls::pki_types::{CertificateDer, pem::PemObject};
    use std::ffi::c_void;

    unsafe extern "C" {
        fn hs_trust_read_system_pem(
            on_file: unsafe extern "C" fn(*mut c_void, *const u8, usize),
            ctx: *mut c_void,
        ) -> i32;
    }

    unsafe extern "C" fn collect(ctx: *mut c_void, data: *const u8, len: usize) {
        // SAFETY: `ctx` is the mutable `RootCertStore` passed below and `data..data+len`
        // is borrowed from `hs_trust_read_system_pem` for the duration of this call.
        let (store, bytes) = unsafe {
            (
                &mut *ctx.cast::<RootCertStore>(),
                std::slice::from_raw_parts(data, len),
            )
        };
        store.add_parsable_certificates(CertificateDer::pem_slice_iter(bytes).flatten());
    }

    let mut store = RootCertStore::empty();
    // SAFETY: `collect` and `store` stay valid until `hs_trust_read_system_pem` returns.
    let rc = unsafe { hs_trust_read_system_pem(collect, (&raw mut store).cast()) };
    if rc != 0 {
        return Err(rc);
    }
    Ok(Arc::new(store))
}

#[cfg(target_os = "ios")]
pub(crate) fn system_roots() -> Result<Arc<RootCertStore>, i32> {
    // iOS uses platform trust evaluation, which cannot return a root store.
    Err(libc::ENOTSUP)
}
