use super::{Armed, Point, Role};
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::os::unix::net::UnixStream;

const SEND_BUFFER: i32 = 4096;
const EFFECTIVE_BUFFER: i32 = if cfg!(target_os = "linux") {
    2 * SEND_BUFFER
} else {
    SEND_BUFFER
};

pub struct Wire {
    armed: Armed,
    connections: u64,
    outcomes: u16,
}

impl Wire {
    pub fn receive(socket: UnixStream) -> io::Result<Self> {
        socket.set_write_timeout(Some(std::time::Duration::from_secs(8)))?;
        socket.set_read_timeout(Some(std::time::Duration::from_secs(8)))?;
        let armed = Armed::receive(socket, |role| role == Role::Wire)?;
        armed.require_controller()?;
        Ok(Self {
            armed,
            connections: 0,
            outcomes: 0,
        })
    }

    pub fn accepted(&mut self, socket: BorrowedFd<'_>) -> io::Result<Option<u64>> {
        let mut actual = 0i32;
        let requested = SEND_BUFFER;
        let size = size_of::<i32>() as libc::socklen_t;
        let mut length = size;
        let fd = socket.as_raw_fd();
        // SAFETY: socket is the live, newly accepted TCP descriptor; both
        // option values are initialized integers of the specified length.
        unsafe {
            if libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&raw const requested).cast(),
                size,
            ) != 0
                || libc::getsockopt(
                    fd,
                    libc::SOL_SOCKET,
                    libc::SO_SNDBUF,
                    (&raw mut actual).cast(),
                    &mut length,
                ) != 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        if length != size || actual != EFFECTIVE_BUFFER {
            return Err(io::Error::other(format!("unexpected SO_SNDBUF: {actual}")));
        }
        self.connections += 1;
        self.receipt(1, self.connections, 0, actual, 0)?;
        Ok(self.wants_outcomes().then_some(self.connections))
    }

    pub fn wants_outcomes(&self) -> bool {
        let plan = self.armed.plan();
        plan.point == Point::WireOutcome && self.outcomes < plan.occurrence
    }

    pub fn outcome(&mut self, connection: u64) -> io::Result<bool> {
        if !self.wants_outcomes() {
            return Ok(false);
        }
        self.outcomes += 1;
        if self.wants_outcomes() {
            return Ok(false);
        }
        self.receipt(2, connection, -1, libc::EPIPE, 0)?;
        Ok(true)
    }

    fn receipt(
        &self,
        operation: u8,
        connection: u64,
        result: i32,
        detail: i32,
        bytes: u32,
    ) -> io::Result<()> {
        let mut row = [0; 21];
        row[0] = operation;
        row[1..9].copy_from_slice(&connection.to_le_bytes());
        row[9..13].copy_from_slice(&result.to_le_bytes());
        row[13..17].copy_from_slice(&detail.to_le_bytes());
        row[17..].copy_from_slice(&bytes.to_le_bytes());
        self.armed.report(&row)
    }
}
