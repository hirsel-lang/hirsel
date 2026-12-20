//! Host end of the development issuer control socketpair (`HUB_PLACES_RIGHT` side 2).
//! Per handle: one-slot desired-state mailbox and one-slot ack over fixed LE u64 tuples.

mod relay;
pub(super) use relay::Relay;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

pub(super) const COMMAND_BYTES: usize = 32;
pub(super) const ACK_BYTES: usize = 24;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u64)]
pub(super) enum CommandTag {
    Pause = 1,
    Resume = 2,
    Revoke = 3,
    Activate = 4,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u64)]
pub(super) enum AckTag {
    Ready = 1,
    Settled = 2,
    Live = 3,
    Retired = 4,
    Failed = 5,
}

impl AckTag {
    pub(super) fn decode(raw: u64) -> Option<Self> {
        match raw {
            1 => Some(Self::Ready),
            2 => Some(Self::Settled),
            3 => Some(Self::Live),
            4 => Some(Self::Retired),
            5 => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CommandFrame {
    pub handle: u64,
    pub epoch: u64,
    pub tag: CommandTag,
    pub deadline_ns: u64,
}

impl CommandFrame {
    pub(super) fn encode(self) -> [u8; COMMAND_BYTES] {
        let mut out = [0u8; COMMAND_BYTES];
        let deadline = match self.tag {
            CommandTag::Pause => self.deadline_ns,
            CommandTag::Resume | CommandTag::Revoke | CommandTag::Activate => 0,
        };
        out[0..8].copy_from_slice(&self.handle.to_le_bytes());
        out[8..16].copy_from_slice(&self.epoch.to_le_bytes());
        out[16..24].copy_from_slice(&(self.tag as u64).to_le_bytes());
        out[24..32].copy_from_slice(&deadline.to_le_bytes());
        out
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct AckFrame {
    pub handle: u64,
    pub epoch: u64,
    pub tag: AckTag,
}

impl AckFrame {
    pub(super) fn decode(bytes: &[u8; ACK_BYTES]) -> Option<Self> {
        let handle = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
        let epoch = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let tag = AckTag::decode(u64::from_le_bytes(bytes[16..24].try_into().unwrap()))?;
        Some(Self { handle, epoch, tag })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct HandleSlot {
    pub next_epoch: u64,
    pub desired: Option<CommandFrame>,
    pub sent_epoch: u64,
    pub ack: Option<AckFrame>,
    pub revoked: bool,
    pub retired: bool,
}

impl Default for HandleSlot {
    fn default() -> Self {
        Self {
            next_epoch: 1,
            desired: None,
            sent_epoch: 0,
            ack: None,
            revoked: false,
            retired: false,
        }
    }
}

pub(super) struct ControlChannel {
    stream: UnixStream,
    closed: bool,
    slots: BTreeMap<u64, HandleSlot>,
    out_buf: [u8; COMMAND_BYTES],
    out_pos: usize,
    out_len: usize,
    in_buf: [u8; ACK_BYTES],
    in_len: usize,
}

impl ControlChannel {
    pub(super) fn new(stream: UnixStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            closed: false,
            slots: BTreeMap::new(),
            out_buf: [0; COMMAND_BYTES],
            out_pos: 0,
            out_len: 0,
            in_buf: [0; ACK_BYTES],
            in_len: 0,
        })
    }

    pub(super) fn is_closed(&self) -> bool {
        self.closed
    }

    pub(super) fn register_handle(&mut self, handle: u64) -> bool {
        if self.closed || handle == 0 || self.slots.len() >= 2 || self.slots.contains_key(&handle) {
            return false;
        }
        self.slots.insert(handle, HandleSlot::default());
        true
    }

    pub(super) fn slot(&self, handle: u64) -> Option<HandleSlot> {
        self.slots.get(&handle).copied()
    }

    /// Enqueue a desired command for `handle` without blocking.
    /// Revoke dominates any queued Pause/Resume/Activate and latches terminal intent.
    pub(super) fn enqueue(
        &mut self,
        handle: u64,
        tag: CommandTag,
        deadline_ns: u64,
    ) -> Result<u64, &'static str> {
        if self.closed {
            return Err("dev control channel closed");
        }
        if tag == CommandTag::Pause && deadline_ns == 0 {
            return Err("missing dev pause deadline");
        }
        let slot = self
            .slots
            .get_mut(&handle)
            .ok_or("unknown dev issuer handle")?;
        if slot.revoked {
            if tag == CommandTag::Revoke {
                return Ok(slot.desired.map_or(slot.sent_epoch, |cmd| cmd.epoch));
            }
            return Err("dev issuer handle already revoked");
        }
        let epoch = slot.next_epoch;
        let next = epoch
            .checked_add(1)
            .ok_or("dev control command epoch exhausted")?;
        slot.next_epoch = next;
        let frame = CommandFrame {
            handle,
            epoch,
            tag,
            deadline_ns: if tag == CommandTag::Pause {
                deadline_ns
            } else {
                0
            },
        };
        if tag == CommandTag::Revoke {
            slot.revoked = true;
        }
        slot.desired = Some(frame);
        Ok(epoch)
    }

    /// Fence every tracked handle (e.g., on EOF or session teardown).
    pub(super) fn fence_all(&mut self) {
        self.closed = true;
        for slot in self.slots.values_mut() {
            slot.revoked = true;
            slot.desired = None;
        }
    }

    /// Nonblocking outbound flush. Revoke commands are prioritized ahead of non-revoke commands.
    pub(super) fn flush_outbound(&mut self) -> io::Result<usize> {
        let mut sent = 0usize;
        loop {
            if self.closed {
                return Ok(sent);
            }
            if self.out_pos < self.out_len {
                match self.stream.write(&self.out_buf[self.out_pos..self.out_len]) {
                    Ok(0) => {
                        self.fence_all();
                        return Ok(sent);
                    }
                    Ok(n) => {
                        self.out_pos += n;
                        if self.out_pos == self.out_len {
                            self.out_pos = 0;
                            self.out_len = 0;
                            sent += 1;
                        }
                        continue;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(sent),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        self.fence_all();
                        return Err(e);
                    }
                }
            }
            let next_handle = self
                .slots
                .iter()
                .find(|(_, slot)| {
                    slot.desired.is_some_and(|cmd| {
                        cmd.tag == CommandTag::Revoke && cmd.epoch > slot.sent_epoch
                    })
                })
                .or_else(|| {
                    self.slots.iter().find(|(_, slot)| {
                        slot.desired.is_some_and(|cmd| cmd.epoch > slot.sent_epoch)
                    })
                })
                .map(|(&handle, _)| handle);
            let Some(handle) = next_handle else {
                return Ok(sent);
            };
            let slot = self.slots.get_mut(&handle).expect("checked above");
            let cmd = slot.desired.expect("checked above");
            self.out_buf = cmd.encode();
            self.out_pos = 0;
            self.out_len = COMMAND_BYTES;
            slot.sent_epoch = cmd.epoch;
        }
    }

    /// Nonblocking inbound ack reader. Ignores stale acks, accepts idempotent duplicates,
    /// and fences all handles on EOF or malformed framing.
    pub(super) fn poll_inbound(&mut self) -> io::Result<Vec<AckFrame>> {
        let mut accepted = Vec::new();
        for _ in 0..32 {
            if self.closed {
                return Ok(accepted);
            }
            match self.stream.read(&mut self.in_buf[self.in_len..ACK_BYTES]) {
                Ok(0) => {
                    self.fence_all();
                    return Ok(accepted);
                }
                Ok(n) => {
                    self.in_len += n;
                    if self.in_len < ACK_BYTES {
                        continue;
                    }
                    self.in_len = 0;
                    let Some(ack) = AckFrame::decode(&self.in_buf) else {
                        self.fence_all();
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "malformed dev control ack frame",
                        ));
                    };
                    if let Some(slot) = self.slots.get_mut(&ack.handle) {
                        if Self::apply_ack_to_slot(slot, ack) {
                            accepted.push(ack);
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(accepted),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.fence_all();
                    return Err(e);
                }
            }
        }
        Ok(accepted)
    }

    fn apply_ack_to_slot(slot: &mut HandleSlot, ack: AckFrame) -> bool {
        if ack.epoch != slot.sent_epoch || slot.desired.is_some_and(|cmd| ack.epoch != cmd.epoch) {
            return false;
        }
        if ack.epoch == 0 && !matches!(ack.tag, AckTag::Ready | AckTag::Failed) {
            return false;
        }
        if ack.epoch != 0
            && !matches!(
                (slot.desired.map(|cmd| cmd.tag), ack.tag),
                (Some(CommandTag::Pause), AckTag::Settled | AckTag::Failed)
                    | (
                        Some(CommandTag::Activate | CommandTag::Resume),
                        AckTag::Live | AckTag::Failed
                    )
                    | (Some(CommandTag::Revoke), AckTag::Retired)
            )
        {
            return false;
        }
        if let Some(prev) = slot.ack {
            if ack.epoch < prev.epoch {
                return false;
            }
            if ack.epoch == prev.epoch {
                return ack.tag == prev.tag;
            }
        }
        slot.ack = Some(ack);
        if ack.tag == AckTag::Retired {
            slot.retired = true;
            slot.revoked = true;
            slot.desired = None;
        }
        true
    }
}
