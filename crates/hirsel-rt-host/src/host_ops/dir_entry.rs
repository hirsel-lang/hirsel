use super::*;
use crate::host::directory_view::valid_component;
use hirsel_core_ids::dir_rights::{DirRights, valid_link_target};

fn taped() -> bool {
    #[cfg(feature = "record")]
    return hirsel_rt_kernel::tasks::running::current_group().is_some()
        || crate::recording::active();
    #[cfg(not(feature = "record"))]
    false
}

pub(super) unsafe fn resolve(
    context: *const Context,
    word: u64,
) -> Option<(*const Provider, u64, DirRights)> {
    let key = word & !DIR_READ_ONLY;
    // SAFETY: the live context pins its static grants and dynamic registry.
    unsafe {
        let (provider, handle, subset) = if key & DYNAMIC_GRANT != 0 {
            let g = host_file::resolve_grant(context, key);
            (g.provider, g.handle, g.dir_subset)
        } else {
            let run = (*context).run.as_ref()?;
            if key == 0 || key > run.capabilities_len as u64 {
                return None;
            }
            let g = &*run.capabilities.add((key - 1) as usize);
            if !g.is(hirsel_core_ids::launch::GrantKind::Dir) {
                return None;
            }
            (g.provider, g.handle & !DIR_READ_ONLY, None)
        };
        let p = provider.as_ref()?;
        let granted = if crate::os::is_os_provider(p) {
            (*p.state.cast::<crate::os::OsProvider>()).dir_rights(handle)?
        } else {
            crate::port::dir_rights(p, handle)?
        };
        let rights = granted.restrict(subset.unwrap_or(granted))?;
        Some((
            provider,
            handle,
            if word & DIR_READ_ONLY != 0 {
                rights.read_only()
            } else {
                rights
            },
        ))
    }
}

/// # Safety
/// The running context pins the Dir designation through this operation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_host_dir_restrict(
    context: *mut Context,
    dir: u64,
    subset: u8,
    site: u64,
) -> Outcome {
    // SAFETY: the live run owns each designation and its provider.
    unsafe {
        let denied = || refused(context, site, libc::EACCES);
        if taped() {
            return denied();
        }
        let Some((provider, handle, rights)) = resolve(context, dir) else {
            return denied();
        };
        let Some(subset) = DirRights::from_bits(subset).and_then(|s| rights.restrict(s)) else {
            return denied();
        };
        let word = (*host_file::files(context))
            .registry
            .dir_grant(*provider, handle, subset);
        Outcome {
            value: word | (dir & DIR_READ_ONLY),
            ..Outcome::default()
        }
    }
}

/// # Safety
/// The checked row supplies a live Dir or HostFile and pins the optional
/// component and carrier. Only a link read has mutable storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_host_dir_entry(
    context: *mut Context,
    op: u8,
    handle: u64,
    name: *const Buffer,
    data: *mut Buffer,
    site: u64,
) -> Outcome {
    // SAFETY: the caller holds these carriers and the matching capability through delivery.
    unsafe {
        let denied = || refused(context, site, libc::EACCES);
        if taped() {
            return denied();
        }
        let mut req = request(op, 0, site, carrier(data));
        if op == CLASSIFY_EXECUTABLE {
            if !name.is_null() || !data.is_null() {
                return denied();
            }
            return hirsel_core_host_file(context, handle, &mut req);
        }
        let Some((provider, key, rights)) = resolve(context, handle) else {
            return denied();
        };
        let Some(name) = name.as_ref() else {
            return denied();
        };
        if name.len == 0 || !valid_component(std::slice::from_raw_parts(name.data, name.len)) {
            return denied();
        }
        req.path = name.data;
        req.path_len = name.len;
        req.handle = key;
        req.mode = rights.bits();
        match op {
            OPEN_REGULAR if data.is_null() => open_file(context, provider, &mut req, true),
            CREATE_EXECUTABLE if rights.create_executable() && data.is_null() => {
                open_file(context, provider, &mut req, false)
            }
            CREATE_LINK
                if rights.create_link()
                    && req.buffer.len != 0
                    && valid_link_target(std::slice::from_raw_parts(
                        req.buffer.data,
                        req.buffer.len,
                    )) =>
            {
                drive(context, provider, &mut req, None)
            }
            READ_LINK if rights.read_link_data() && !data.is_null() => {
                let out = drive(context, provider, &mut req, None);
                if out.status == 0 && out.error == IoError::OK {
                    (*data).len = req.buffer.len;
                }
                out
            }
            _ => denied(),
        }
    }
}
