//! Host end of the development issuer control socketpair (`HUB_PLACES_RIGHT` side 2).
//! Per handle: one-slot desired-state mailbox and one-slot ack over fixed LE u64 tuples.
#![cfg_attr(not(test), allow(dead_code))]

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

impl CommandTag {
    pub(super) fn decode(raw: u64) -> Option<Self> {
        match raw {
            1 => Some(Self::Pause),
            2 => Some(Self::Resume),
            3 => Some(Self::Revoke),
            4 => Some(Self::Activate),
            _ => None,
        }
    }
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

    pub(super) fn decode(bytes: &[u8; COMMAND_BYTES]) -> Option<Self> {
        let handle = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
        let epoch = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let tag = CommandTag::decode(u64::from_le_bytes(bytes[16..24].try_into().unwrap()))?;
        let deadline_ns = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
        if handle == 0 || epoch == 0 || matches!(tag, CommandTag::Pause) != (deadline_ns != 0) {
            return None;
        }
        Some(Self {
            handle,
            epoch,
            tag,
            deadline_ns,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct AckFrame {
    pub handle: u64,
    pub epoch: u64,
    pub tag: AckTag,
}

impl AckFrame {
    pub(super) fn encode(self) -> [u8; ACK_BYTES] {
        let mut out = [0u8; ACK_BYTES];
        out[0..8].copy_from_slice(&self.handle.to_le_bytes());
        out[8..16].copy_from_slice(&self.epoch.to_le_bytes());
        out[16..24].copy_from_slice(&(self.tag as u64).to_le_bytes());
        out
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    #[test]
    fn command_and_ack_frames_roundtrip_and_reject_invalid_tags_and_nonzero_unused_deadlines() {
        for (tag, deadline) in [
            (CommandTag::Pause, 12345),
            (CommandTag::Resume, 0),
            (CommandTag::Revoke, 0),
            (CommandTag::Activate, 0),
        ] {
            let frame = CommandFrame {
                handle: 9,
                epoch: 3,
                tag,
                deadline_ns: deadline,
            };
            assert_eq!(CommandFrame::decode(&frame.encode()), Some(frame));
        }
        let mut bad = CommandFrame {
            handle: 9,
            epoch: 3,
            tag: CommandTag::Resume,
            deadline_ns: 0,
        }
        .encode();
        bad[24..32].copy_from_slice(&7u64.to_le_bytes());
        assert_eq!(CommandFrame::decode(&bad), None);
        let mut bad_tag = [0u8; COMMAND_BYTES];
        bad_tag[16..24].copy_from_slice(&99u64.to_le_bytes());
        assert_eq!(CommandFrame::decode(&bad_tag), None);

        for tag in [
            AckTag::Ready,
            AckTag::Settled,
            AckTag::Live,
            AckTag::Retired,
            AckTag::Failed,
        ] {
            let ack = AckFrame {
                handle: 4,
                epoch: 2,
                tag,
            };
            assert_eq!(AckFrame::decode(&ack.encode()), Some(ack));
        }
        let mut bad_ack = [0u8; ACK_BYTES];
        bad_ack[16..24].copy_from_slice(&6u64.to_le_bytes());
        assert_eq!(AckFrame::decode(&bad_ack), None);
    }

    #[test]
    fn control_channel_handles_lifecycle_stale_acks_duplicates_and_epoch_wrap() {
        let (host, mut guest) = UnixStream::pair().unwrap();
        let mut channel = ControlChannel::new(host).unwrap();
        assert!(channel.register_handle(11));
        assert!(!channel.register_handle(11));
        assert!(!channel.register_handle(0));

        // Initial Ready at epoch 0 is accepted; duplicate Ready at epoch 0 is idempotent.
        let ready = AckFrame {
            handle: 11,
            epoch: 0,
            tag: AckTag::Ready,
        };
        guest.write_all(&ready.encode()).unwrap();
        guest.write_all(&ready.encode()).unwrap();
        assert_eq!(channel.poll_inbound().unwrap(), vec![ready, ready]);

        let e1 = channel.enqueue(11, CommandTag::Activate, 0).unwrap();
        assert_eq!(e1, 1);
        assert_eq!(channel.flush_outbound().unwrap(), 1);
        let mut wire = [0u8; COMMAND_BYTES];
        guest.read_exact(&mut wire).unwrap();
        assert_eq!(
            CommandFrame::decode(&wire),
            Some(CommandFrame {
                handle: 11,
                epoch: 1,
                tag: CommandTag::Activate,
                deadline_ns: 0,
            })
        );

        // Stale epoch 0 and future epoch 2 acks are ignored; matching epoch 1 Live is accepted.
        let live = AckFrame {
            handle: 11,
            epoch: 1,
            tag: AckTag::Live,
        };
        let future = AckFrame {
            handle: 11,
            epoch: 2,
            tag: AckTag::Settled,
        };
        guest.write_all(&future.encode()).unwrap();
        guest.write_all(&live.encode()).unwrap();
        guest.write_all(&ready.encode()).unwrap();
        assert_eq!(channel.poll_inbound().unwrap(), vec![live]);

        // Epoch wrap refuses cleanly.
        channel.slots.get_mut(&11).unwrap().next_epoch = u64::MAX;
        assert!(channel.enqueue(11, CommandTag::Pause, 500).is_err());

        // Reset epoch to verify Revoke -> Retired and refusal of post-revoke commands.
        channel.slots.get_mut(&11).unwrap().next_epoch = 2;
        let e2 = channel.enqueue(11, CommandTag::Revoke, 0).unwrap();
        assert_eq!(e2, 2);
        assert!(channel.enqueue(11, CommandTag::Resume, 0).is_err());
        assert_eq!(channel.enqueue(11, CommandTag::Revoke, 0).unwrap(), 2);
        assert_eq!(channel.flush_outbound().unwrap(), 1);
        guest.read_exact(&mut wire).unwrap();
        assert_eq!(CommandFrame::decode(&wire).unwrap().tag, CommandTag::Revoke);

        let retired = AckFrame {
            handle: 11,
            epoch: 2,
            tag: AckTag::Retired,
        };
        guest.write_all(&retired.encode()).unwrap();
        assert_eq!(channel.poll_inbound().unwrap(), vec![retired]);
        assert!(channel.slot(11).unwrap().retired);
    }

    #[test]
    fn revoke_dominates_resume_on_full_socket_buffer_and_eof_fences_all_handles() {
        let (host, mut guest) = UnixStream::pair().unwrap();
        guest.set_nonblocking(true).unwrap();
        let mut channel = ControlChannel::new(host).unwrap();
        assert!(channel.register_handle(1));
        assert!(channel.register_handle(2));

        // Fill the kernel send buffer until flush_outbound stops on WouldBlock.
        let mut filled = 0usize;
        for i in 0..200_000 {
            let tag = if i % 2 == 0 {
                CommandTag::Pause
            } else {
                CommandTag::Resume
            };
            channel.enqueue(1, tag, 1000).unwrap();
            let flushed = channel.flush_outbound().unwrap();
            if flushed == 0 {
                break;
            }
            filled += flushed;
        }
        assert!(filled > 0);
        // Enqueue Resume then Revoke on handle 2 while the socket is full;
        // Revoke overwrites the single desired slot without blocking.
        channel.enqueue(2, CommandTag::Resume, 0).unwrap();
        let revoke_epoch = channel.enqueue(2, CommandTag::Revoke, 0).unwrap();
        assert_eq!(
            channel.slot(2).unwrap().desired.unwrap().tag,
            CommandTag::Revoke
        );
        assert_eq!(
            channel.slot(2).unwrap().desired.unwrap().epoch,
            revoke_epoch
        );

        // Drain the guest side and verify handle 2's Revoke arrives (never its superseded Resume).
        let mut saw_handle2_revoke = false;
        let mut saw_handle2_resume = false;
        let mut raw = [0u8; COMMAND_BYTES];
        let mut raw_len = 0usize;
        for _ in 0..500_000 {
            let _ = channel.flush_outbound().unwrap();
            match guest.read(&mut raw[raw_len..COMMAND_BYTES]) {
                Ok(0) => break,
                Ok(n) => {
                    raw_len += n;
                    if raw_len == COMMAND_BYTES {
                        raw_len = 0;
                        let cmd = CommandFrame::decode(&raw).unwrap();
                        if cmd.handle == 2 {
                            match cmd.tag {
                                CommandTag::Revoke => saw_handle2_revoke = true,
                                CommandTag::Resume => saw_handle2_resume = true,
                                _ => {}
                            }
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if saw_handle2_revoke {
                        break;
                    }
                }
                Err(e) => panic!("unexpected read error: {e}"),
            }
        }
        assert!(saw_handle2_revoke);
        assert!(!saw_handle2_resume);

        // Closing the guest end fences all handles immediately on poll_inbound.
        drop(guest);
        assert!(channel.poll_inbound().unwrap().is_empty());
        assert!(channel.is_closed());
        assert!(channel.slot(1).unwrap().revoked);
        assert!(channel.slot(2).unwrap().revoked);
    }
}
