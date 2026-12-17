use crate::dir_rights::DirRights;
use std::fmt;

pub const DIR_VIEW_PREFIX: &str = "\0view:";

pub fn dir_view_slot(path: &str, read_only: bool, names: &[&str]) -> Result<String, &'static str> {
    if names
        .iter()
        .any(|name| name.is_empty() || name.contains([',', ':']))
    {
        return Err("invalid DirView right");
    }
    let mode = if read_only { "ro" } else { "rw" };
    let slot = format!("{DIR_VIEW_PREFIX}{mode}:{}:{path}", names.join(","));
    dir_view_slot_parts(&slot)?;
    Ok(slot)
}

pub fn dir_view_slot_parts(slot: &str) -> Result<Option<(&str, bool, DirRights)>, &'static str> {
    let Some(body) = slot.strip_prefix(DIR_VIEW_PREFIX) else {
        return Ok(None);
    };
    let (mode, body) = body.split_once(':').ok_or("missing DirView mode")?;
    let read_only = match mode {
        "ro" => true,
        "rw" => false,
        _ => return Err("invalid DirView mode"),
    };
    let (names, path) = body.split_once(':').ok_or("missing DirView root")?;
    if path.is_empty() || path.contains('\0') {
        return Err("DirView requires a nonempty path without NUL");
    }
    let mut bits = 0;
    if !names.is_empty() {
        for name in names.split(',') {
            let bit = match name {
                "read_link_data" => 1,
                "classify_executable" => 2,
                "create_executable" => 4,
                "create_link" => 8,
                _ => return Err("unknown DirView right"),
            };
            if bits & bit != 0 {
                return Err("duplicate DirView right");
            }
            bits |= bit;
        }
    }
    let rights = DirRights::from_bits(bits).ok_or("invalid DirView rights")?;
    if read_only && rights.read_only() != rights {
        return Err("read-only DirView cannot grant creation");
    }
    Ok(Some((path, read_only, rights)))
}

pub struct DirViewAudit<'a> {
    pub ordinal: usize,
    pub path: &'a str,
    pub read_only: bool,
    pub names: &'a str,
}

impl<'a> DirViewAudit<'a> {
    pub fn from_slot(ordinal: usize, slot: &'a str) -> Option<Self> {
        let (path, read_only, _) = dir_view_slot_parts(slot).ok()??;
        let names = slot.strip_prefix(DIR_VIEW_PREFIX)?.split(':').nth(1)?;
        Some(Self {
            ordinal,
            path,
            read_only,
            names,
        })
    }
}

impl fmt::Display for DirViewAudit<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Dir[{}] DirView(path: {:?}, read_only: {}, rights: [{}])",
            self.ordinal, self.path, self.read_only, self.names
        )
    }
}
