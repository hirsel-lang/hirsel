use super::provider::Ledger;
use super::{CHUNK, CLOSE, CLOSED, invalid};
use std::io;
use std::mem::{offset_of, size_of};
use std::ptr;

const PHYSICAL: usize = 256 << 20;
const STACK_ROOM: usize = 704 << 10;

#[repr(C)]
struct Call {
    owner: *mut std::ffi::c_void,
    session: *mut u8,
    src: *const u8,
    dst: *mut u8,
    len: u64,
    cap: u64,
    pledge: u64,
    wire_limit: u64,
    plain_limit: u64,
    work_left: u64,
    op: u32,
    reserved: u32,
}

#[derive(Default)]
#[repr(C)]
pub(super) struct Reply {
    session: *mut u8,
    pub consumed: u64,
    pub produced: u64,
    pub size: u64,
    work_used: u64,
    pub status: u32,
    detail: u32,
}

const _: () = {
    assert!(size_of::<Call>() == 88);
    assert!(offset_of!(Call, owner) == 0);
    assert!(offset_of!(Call, session) == 8);
    assert!(offset_of!(Call, src) == 16);
    assert!(offset_of!(Call, dst) == 24);
    assert!(offset_of!(Call, len) == 32);
    assert!(offset_of!(Call, cap) == 40);
    assert!(offset_of!(Call, pledge) == 48);
    assert!(offset_of!(Call, wire_limit) == 56);
    assert!(offset_of!(Call, plain_limit) == 64);
    assert!(offset_of!(Call, work_left) == 72);
    assert!(offset_of!(Call, op) == 80);
    assert!(offset_of!(Call, reserved) == 84);
    assert!(size_of::<Reply>() == 48);
    assert!(offset_of!(Reply, session) == 0);
    assert!(offset_of!(Reply, consumed) == 8);
    assert!(offset_of!(Reply, produced) == 16);
    assert!(offset_of!(Reply, size) == 24);
    assert!(offset_of!(Reply, work_used) == 32);
    assert!(offset_of!(Reply, status) == 40);
    assert!(offset_of!(Reply, detail) == 44);
};

#[link(name = "hirsel_release_zstd", kind = "static")]
unsafe extern "C" {
    fn hirsel_release_zstd_v1(call: *const Call, reply: *mut Reply);
}

pub(super) struct Session {
    owner: Vec<Ledger>,
    token: *mut u8,
    stack: (usize, usize),
    wire: u64,
    plain: u64,
    work: u64,
}

impl Session {
    pub fn new(wire: u64, plain: u64) -> io::Result<Self> {
        let mut owner = Vec::new();
        owner.try_reserve_exact(1).map_err(io::Error::other)?;
        owner.push(Ledger::new(
            PHYSICAL - 2 * CHUNK - size_of::<Ledger>() - size_of::<Self>(),
        ));
        Ok(Self {
            owner,
            token: ptr::null_mut(),
            stack: crate::host::release_stack::stack_bounds()
                .ok_or_else(|| invalid("unknown release codec stack"))?,
            wire,
            plain,
            work: u64::MAX,
        })
    }

    pub fn call(
        &mut self,
        op: u32,
        pledge: u64,
        input: &[u8],
        output: &mut [u8],
    ) -> io::Result<Reply> {
        let call = Call {
            owner: self.owner.as_mut_ptr().cast(),
            session: self.token,
            src: input.as_ptr(),
            dst: output.as_mut_ptr(),
            len: input.len() as u64,
            cap: output.len() as u64,
            pledge,
            wire_limit: self.wire,
            plain_limit: self.plain,
            work_left: self.work,
            op,
            reserved: 0,
        };
        let mut reply = Reply {
            status: 32,
            ..Reply::default()
        };
        let sp = crate::host::release_stack::stack_pointer();
        if sp.saturating_sub(self.stack.0) < STACK_ROOM + 4096 || sp >= self.stack.1 {
            return Err(invalid("insufficient release codec stack"));
        }
        if self.owner[0].fault || self.token != self.owner[0].token() {
            return Err(invalid("invalid release session"));
        }
        if self.work == 0 && op != CLOSE {
            return Err(invalid("release codec work exhausted"));
        }
        // SAFETY: one synchronous call, exclusive ledger, live token, disjoint
        // initialized spans. The component cannot retain either borrowed span.
        unsafe { hirsel_release_zstd_v1(&call, &mut reply) };
        self.token = ptr::null_mut();
        self.work = self
            .work
            .checked_sub(reply.work_used)
            .ok_or_else(|| invalid("release work overcount"))?;
        if reply.status >= 16 && reply.session.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("release codec stopped with status {}", reply.status),
            ));
        }
        if self.owner[0].fault
            || reply.session != self.owner[0].token()
            || (!call.session.is_null() && op != CLOSE && reply.session != call.session)
            || (op == CLOSE) != reply.session.is_null()
        {
            return Err(invalid("release session lost"));
        }
        self.token = reply.session;
        if reply.status >= 16 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("release codec error {} ({})", reply.status, reply.detail),
            ));
        }
        if reply.consumed > call.len
            || reply.produced > call.cap
            || reply.detail != 0
            || (op != super::STEP && reply.consumed != 0)
        {
            return Err(invalid("invalid release codec reply"));
        }
        Ok(reply)
    }

    pub fn close(&mut self) -> io::Result<()> {
        if self.token.is_null() {
            return Ok(());
        }
        let result = self.call(CLOSE, 0, &[], &mut []);
        self.token = ptr::null_mut();
        if result?.status != CLOSED || !self.owner[0].empty() {
            return Err(invalid("release codec cleanup failed"));
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_work_allows_close_after_header_retry() {
        let mut session = Session::new(14, 1).unwrap();
        let reply = session
            .call(super::super::OPEN_DECODE, 0, &[0x28], &mut [])
            .unwrap();
        assert_eq!(reply.status, super::super::NEED_INPUT);
        assert!(session.work < u64::MAX);
        session.work = 0;
        assert!(
            session
                .call(super::super::OPEN_DECODE, 0, &[0x28, 0xb5], &mut [])
                .is_err()
        );
        session.close().unwrap();
        assert!(session.owner[0].empty());
    }
}
