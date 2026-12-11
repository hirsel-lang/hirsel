use super::{Arc, Client, ConnCore, SendOutcome, conn_send};
use crate::Context;

/// Opaque guest send capability. Serving uses the counted channel address.
/// Recording gives each cloned capability an identity for its own CLOSE frame.
#[repr(C)]
pub struct ClientH {
    #[cfg(feature = "record")]
    client: Client,
    #[cfg(not(feature = "record"))]
    _opaque: [u8; 0],
}

impl ClientH {
    pub fn publish(client: Client) -> *mut Self {
        #[cfg(feature = "record")]
        {
            Box::into_raw(Box::new(Self { client }))
        }
        #[cfg(not(feature = "record"))]
        {
            Arc::into_raw(client.0).cast_mut().cast()
        }
    }

    /// # Safety
    /// The guest pins this live send capability while borrowing its channel.
    pub(crate) unsafe fn channel(handle: *mut Self) -> *const ConnCore {
        #[cfg(feature = "record")]
        {
            unsafe { Arc::as_ptr(&(*handle).client.0) }
        }
        #[cfg(not(feature = "record"))]
        {
            handle.cast()
        }
    }

    /// # Safety
    /// The caller consumes exactly one guest-owned capability.
    pub unsafe fn take(handle: *mut Self) -> Client {
        #[cfg(feature = "record")]
        {
            unsafe { Box::from_raw(handle).client }
        }
        #[cfg(not(feature = "record"))]
        {
            Client(unsafe { Arc::from_raw(handle.cast()) })
        }
    }
}

/// `conn.send` (`wait`) and `conn.try_send`.
/// # Safety
/// A live client borrow and an initialized item of the connection's layout.
#[unsafe(no_mangle)]
#[expect(clippy::unreachable, reason = "a stackful send never parks")]
pub unsafe extern "C" fn hirsel_core_conn_send(
    context: *mut Context,
    client: *mut ClientH,
    value: *mut u8,
    site: u64,
    wait: bool,
) -> SendOutcome {
    #[cfg(all(hirsel_fault_laws, feature = "testing"))]
    // SAFETY: this operation pins the context and any handle through the fixture callback.
    unsafe {
        crate::fault_fixture::hit(
            crate::fault_fixture::Point::BeforeConnSend,
            context,
            std::ptr::null_mut(),
            0,
        )
    };
    // SAFETY: by the contract; the stackful form never parks returning.
    let sent = unsafe { conn_send::<false>(context, client, value, site, wait, false) }
        .unwrap_or_else(|| unreachable!());
    #[cfg(all(hirsel_fault_laws, feature = "testing"))]
    // SAFETY: this operation pins its live arguments through the point.
    unsafe {
        crate::fault_fixture::hit(
            crate::fault_fixture::Point::AfterConnSend,
            context,
            std::ptr::null_mut(),
            u8::from(sent.status == 0 && sent.outcome == 0),
        )
    };
    sent
}
