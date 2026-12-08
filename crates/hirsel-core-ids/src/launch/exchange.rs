//! Numbered call frames on one execution's `HIRSEL_PLACES` attachment. Management
//! frames have a different grammar. The installed window is not a field of an issue.
use std::num::{NonZeroU32, NonZeroU64};

#[cfg(test)]
mod tests;

pub const HUB: u8 = 0x09;
pub const CHILD: u8 = 0x0a;
pub const CANCEL: u8 = 0x0b;
pub const ANSWER: u8 = 0x80;
pub const MAX_ARGUMENT: usize = 65_536;
pub const HUB_HEADER: usize = 29;
pub const CHILD_HEADER: usize = HUB_HEADER + 42;
pub const ANSWER_HEADER: usize = 10;
pub const MAX_TIMEOUT_MS: u32 = 10_000;

/// Direction of a verified serving slot and its host-only Describe export.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u32)]
pub enum HostDirection {
    ToHub = 0,
    FromHub = 1,
}

/// Aggregate number of numbered requests on one source, in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceWindow(NonZeroU32);

impl SourceWindow {
    pub const MAX: u32 = 32;
    pub const DEFAULT: Self = Self(NonZeroU32::new(8).unwrap());

    pub fn from_installed(word: u32) -> Option<Self> {
        NonZeroU32::new(word)
            .filter(|w| w.get() <= Self::MAX)
            .map(Self)
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

pub fn valid_birth(bytes: &[u8; 41]) -> bool {
    bytes[0] == b'c'
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(b))
}

pub fn valid_reply(reply: &[u8]) -> bool {
    match reply {
        [0, payload @ ..] => payload.len() <= MAX_ARGUMENT,
        [3 | 4 | 5 | 10 | 20..=24] => true,
        _ => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Target<'a> {
    Hub,
    Child { wake: bool, birth: &'a [u8; 41] },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Message<'a> {
    Issue {
        slot: u64,
        timeout_ms: u32,
        target: Target<'a>,
        argument: &'a [u8],
    },
    Cancel,
    /// Status followed by canonical result bytes on success; status alone otherwise.
    Answer(&'a [u8]),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Exchange<'a> {
    pub id: NonZeroU64,
    pub message: Message<'a>,
}

/// Upper bound after just the opcode arrives, before reserving or reading its body.
pub fn max_body(opcode: u8) -> Option<usize> {
    Some(match opcode {
        HUB => HUB_HEADER + MAX_ARGUMENT,
        CHILD => CHILD_HEADER + MAX_ARGUMENT,
        CANCEL => 9,
        ANSWER => ANSWER_HEADER + MAX_ARGUMENT,
        _ => return None,
    })
}

impl<'a> Exchange<'a> {
    /// Accept one whole body after its u64le frame length was checked.
    pub fn decode(body: &'a [u8]) -> Option<Self> {
        let (&op, rest) = body.split_first()?;
        if body.len() > max_body(op)? {
            return None;
        }
        let (id, rest) = rest.split_first_chunk()?;
        let id = NonZeroU64::new(u64::from_le_bytes(*id))?;
        let message = match op {
            CANCEL if rest.is_empty() => Message::Cancel,
            ANSWER if valid_reply(rest) => Message::Answer(rest),
            HUB | CHILD => {
                let (slot, rest) = rest.split_first_chunk()?;
                let (ms, rest) = rest.split_first_chunk()?;
                let (target, rest) = if op == CHILD {
                    let (&start @ (0 | 1), rest) = rest.split_first()? else {
                        return None;
                    };
                    let (birth, rest) = rest.split_first_chunk()?;
                    if !valid_birth(birth) {
                        return None;
                    }
                    (
                        Target::Child {
                            wake: start == 1,
                            birth,
                        },
                        rest,
                    )
                } else {
                    (Target::Hub, rest)
                };
                let (len, argument) = rest.split_first_chunk()?;
                if u64::from_le_bytes(*len) != argument.len() as u64 {
                    return None;
                }
                Message::Issue {
                    slot: u64::from_le_bytes(*slot),
                    timeout_ms: u32::from_le_bytes(*ms),
                    target,
                    argument,
                }
            }
            _ => return None,
        };
        Some(Self { id, message })
    }

    /// Emit only canonical, bounded frames; callers cannot select a class or mint an id
    /// by putting bytes in the application argument.
    pub fn encode(&self) -> Option<Vec<u8>> {
        let (op, size) = match &self.message {
            Message::Issue {
                target, argument, ..
            } if argument.len() <= MAX_ARGUMENT => match target {
                Target::Hub => (HUB, HUB_HEADER + argument.len()),
                Target::Child { birth, .. } if valid_birth(birth) => {
                    (CHILD, CHILD_HEADER + argument.len())
                }
                _ => return None,
            },
            Message::Answer(reply) if valid_reply(reply) => (ANSWER, 9 + reply.len()),
            Message::Cancel => (CANCEL, 9),
            _ => return None,
        };
        let mut out = Vec::with_capacity(8 + size);
        out.extend((size as u64).to_le_bytes());
        out.push(op);
        out.extend(self.id.get().to_le_bytes());
        match &self.message {
            Message::Issue {
                slot,
                timeout_ms,
                target,
                argument,
            } => {
                out.extend(slot.to_le_bytes());
                out.extend(timeout_ms.to_le_bytes());
                if let Target::Child { wake, birth } = target {
                    out.push(u8::from(*wake));
                    out.extend_from_slice(birth.as_slice());
                }
                out.extend((argument.len() as u64).to_le_bytes());
                out.extend_from_slice(argument);
            }
            Message::Cancel => (),
            Message::Answer(reply) => out.extend_from_slice(reply),
        }
        Some(out)
    }
}
