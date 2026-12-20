use crate::sealed_store::Vault;
use hirsel_core_net::secret_rights::{self, ENTRY_SECRET, SecretRight};
use std::{io, path::Path};

#[derive(Clone)]
pub struct Entry {
    label: u64,
    name: String,
    policy: String,
}

impl Entry {
    pub fn secret(index: u32, name: &str, policy: String) -> Self {
        Self {
            label: secret_rights::label(ENTRY_SECRET, index),
            name: name.into(),
            policy,
        }
    }
}

pub(crate) fn rights(entries: &[Entry], state: &Path) -> io::Result<Vec<SecretRight>> {
    let vault = Vault::at(state);
    entries
        .iter()
        .map(|entry| {
            let name = &entry.name;
            if crate::sealed_store::is_host_reserved(name) {
                return Err(crate::sealed_store::refused_detail(format!(
                    "sealed secret `{name}` is host-reserved"
                )));
            }
            let material = vault.resolve(name)?;
            Ok(SecretRight {
                label: entry.label,
                policy: entry.policy.clone(),
                material,
            })
        })
        .collect()
}
