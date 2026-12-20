pub fn valid_hub_entry(entry: &str) -> bool {
    let bytes = entry.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

pub enum HubBindings {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubEntryBinding {
    pub name: String,
    pub key: Vec<u8>,
    pub args: Vec<u8>,
    pub result: Vec<u8>,
    pub bytes_max: u64,
    pub steps: u64,
    pub reply_max: u64,
}

impl HubBindings {
    pub fn bind_genesis(bytes: &mut [u8], hub: &str, version: u64) -> bool {
        let Some((present, rest)) = bytes.split_at_mut_checked(4) else {
            return false;
        };
        if present != 1u32.to_le_bytes() {
            return false;
        }
        let Some((length, rest)) = rest.split_at_mut_checked(4) else {
            return false;
        };
        if u32::from_le_bytes(length.try_into().expect("four bytes")) as usize != hub.len() {
            return false;
        }
        let Some((name, rest)) = rest.split_at_mut_checked(hub.len()) else {
            return false;
        };
        let Some(slot) = rest.get_mut(..8) else {
            return false;
        };
        if name != hub.as_bytes() || slot != [0; 8] || version == 0 {
            return false;
        }
        slot.copy_from_slice(&version.to_le_bytes());
        true
    }
}

impl super::Metadata {
    pub fn with_hub_binding_bytes(mut self, bytes: Vec<u8>) -> Self {
        self.hub_bindings = bytes;
        self
    }
}
