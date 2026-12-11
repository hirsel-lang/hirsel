use super::{Plan, Point, Role, invalid};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

pub const FIXTURE_FLAG: &[u8] = b"--hirsel-fault-fixture=";

/// One fixture invocation. The parent writes and closes the plan half of the
/// channel before exec. The configured fixture validates its own operands.
pub struct Fixture {
    socket: UnixStream,
    plan: Plan,
    operands: Vec<Vec<u8>>,
}

impl Fixture {
    pub fn receive(mut socket: UnixStream) -> io::Result<Self> {
        let plan = Plan::receive(&socket)?;
        if plan.point != Point::RuntimeStartup {
            return Err(invalid());
        }
        let mut count = [0];
        socket.read_exact(&mut count)?;
        if count[0] > 4 {
            return Err(invalid());
        }
        let mut operands = Vec::with_capacity(usize::from(count[0]));
        for _ in 0..count[0] {
            let mut size = [0];
            socket.read_exact(&mut size)?;
            if !(1..128).contains(&size[0]) {
                return Err(invalid());
            }
            let mut operand = vec![0; usize::from(size[0])];
            socket.read_exact(&mut operand)?;
            if operand.contains(&0) {
                return Err(invalid());
            }
            operands.push(operand);
        }
        if socket.read(&mut count)? != 0 {
            return Err(invalid());
        }
        Ok(Self {
            socket,
            plan,
            operands,
        })
    }

    /// Acknowledge admission exactly once and retire the connected endpoint
    /// before the fixture can start a guest or fork a worker.
    pub fn admit(mut self) -> io::Result<Vec<Vec<u8>>> {
        self.socket.write_all(&[0, 1, Role::Runtime as u8])?;
        self.plan.send(&self.socket)?;
        Ok(self.operands)
    }
}
