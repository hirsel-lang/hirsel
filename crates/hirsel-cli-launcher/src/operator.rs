use std::path::Path;
pub fn operator_uid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

pub(crate) fn uid_name(uid: u32) -> Option<String> {
    let mut pwd = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut buf = vec![0u8; 4096];
    let mut result = std::ptr::null_mut();
    // SAFETY: `pwd` and `buf` are valid writable buffers for `getpwuid_r`.
    let rc = unsafe {
        libc::getpwuid_r(
            uid as libc::uid_t,
            pwd.as_mut_ptr(),
            buf.as_mut_ptr().cast::<libc::c_char>(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return None;
    }
    // SAFETY: `getpwuid_r` succeeded and populated `pwd` with a NUL-terminated `pw_name`.
    let name_ptr = unsafe { (*result).pw_name };
    if name_ptr.is_null() {
        return None;
    }
    // SAFETY: `pw_name` points to a NUL-terminated C string inside `buf`.
    let name = unsafe { std::ffi::CStr::from_ptr(name_ptr) }
        .to_str()
        .ok()?
        .to_owned();
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'\'' | b'"' | b'`' | b'\\' | b'$'))
    {
        return None;
    }
    Some(name)
}

pub(crate) fn service_user_hint(
    current_uid: u32,
    owner_uid: u32,
    config_dir: Option<&Path>,
) -> Option<String> {
    if current_uid == owner_uid {
        return None;
    }
    let (owner, sudo_user) = match uid_name(owner_uid) {
        Some(name) => (format!("{name} (uid {owner_uid})"), name),
        None => (format!("uid {owner_uid}"), format!("#{owner_uid}")),
    };
    let command = match config_dir {
        Some(dir) => format!(
            "sudo -u {sudo_user} env XDG_CONFIG_HOME={} hirsel ...",
            dir.display()
        ),
        None => format!("sudo -u {sudo_user} hirsel ..."),
    };
    Some(format!(
        "owned by {owner}, current uid is {current_uid}; run as that user: {command}"
    ))
}
