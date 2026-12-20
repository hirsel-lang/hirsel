use std::io;

#[path = "session_codec.rs"]
mod codec;
pub(crate) use codec::{Reader, Wire, Writer};

pub const MAX_FRAME: usize = hirsel_config_schema::launch::LAUNCHER_FRAME as usize;

pub fn malformed(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Group {
    pub name: String,
    pub incarnation: u64,
}

/// The supervisor's role tag. The launcher starts only serving children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Serving(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Child {
    pub group: Group,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Serve {
    pub activation: u64,
    pub candidate: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Serving(u64, Serve),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub group: Group,
    pub assembly: Vec<u8>,
    pub args: Vec<String>,
    pub mode: Mode,
    pub generation: [u8; 32],
}

impl Launch {
    pub fn child(&self) -> Child {
        let Mode::Serving(generation, _) = self.mode;
        Child {
            group: self.group.clone(),
            role: Role::Serving(generation),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Hello,
    Bind(Group, String, String),
    Close(Group),
    Start(Launch),
    Kill(Child),
    Acknowledge(Child),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Code(i32),
    Signal(i32),
    Unconfirmed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub status: Status,
    pub readable: bool,
    pub oom_kills: Option<u64>,
    pub ordered_stop: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Pending,
    Started,
    Exited(End),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Held,
    UnknownGroup,
    Image(String),
    Spawn(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub generation: [u8; 32],
    pub activation: u64,
    pub assembly: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildState {
    pub child: Child,
    pub phase: Phase,
    pub selection: Option<Selection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Launched(Child, Phase),
    Refused(Child, Refusal),
    Bound(Group, String, String),
    BindFailed(Group, String),
    Closed(Group),
    Ended(Child, End),
    Inventory(Vec<ChildState>, Vec<Group>),
    Arrived(Group),
}

impl Wire for Group {
    fn put(&self, w: &mut Writer) {
        w.bytes(self.name.as_bytes());
        w.u64(self.incarnation);
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            name: r.string()?,
            incarnation: r.u64()?,
        })
    }
}

impl Wire for Role {
    fn put(&self, w: &mut Writer) {
        let Self::Serving(generation) = *self;
        w.u32(1);
        w.u64(generation);
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        match r.u32()? {
            1 => Ok(Self::Serving(r.u64()?)),
            _ => Err(malformed("role tag")),
        }
    }
}

impl Wire for Child {
    fn put(&self, w: &mut Writer) {
        self.group.put(w);
        self.role.put(w);
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            group: Group::get(r)?,
            role: Role::get(r)?,
        })
    }
}

impl Wire for Status {
    fn put(&self, w: &mut Writer) {
        match *self {
            Status::Code(code) => (w.u32(0), w.i32(code)).1,
            Status::Signal(signal) => (w.u32(1), w.i32(signal)).1,
            Status::Unconfirmed => w.u32(2),
        }
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.u32()? {
            0 => Status::Code(r.i32()?),
            1 => Status::Signal(r.i32()?),
            2 => Status::Unconfirmed,
            _ => return Err(malformed("status tag")),
        })
    }
}

/// The wire keeps the child report slot, which this launcher never fills.
impl Wire for End {
    fn put(&self, w: &mut Writer) {
        self.status.put(w);
        w.u32(0);
        w.bool(self.readable);
        w.option(&self.oom_kills, |w, v| w.u64(*v));
        w.bool(self.ordered_stop);
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        let status = Status::get(r)?;
        if r.u32()? != 0 {
            return Err(malformed("unexpected child report"));
        }
        Ok(Self {
            status,
            readable: r.bool()?,
            oom_kills: r.option(Reader::u64)?,
            ordered_stop: r.bool()?,
        })
    }
}

impl Wire for Phase {
    fn put(&self, w: &mut Writer) {
        match self {
            Self::Pending => w.u32(2),
            Self::Started => w.u32(0),
            Self::Exited(end) => (w.u32(1), end.put(w)).1,
        }
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.u32()? {
            2 => Self::Pending,
            0 => Self::Started,
            1 => Self::Exited(End::get(r)?),
            _ => return Err(malformed("phase tag")),
        })
    }
}

impl Wire for Selection {
    fn put(&self, w: &mut Writer) {
        w.u64(self.activation);
        w.bytes(&self.assembly);
        w.0.extend_from_slice(&self.generation);
    }
    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            activation: r.u64()?,
            assembly: r.bytes()?,
            generation: r.fixed()?,
        })
    }
}

/// The wire keeps the answer and Store acceptance slots, which this launcher
/// never fills.
impl Wire for ChildState {
    fn put(&self, w: &mut Writer) {
        self.child.put(w);
        self.phase.put(w);
        w.option(&self.selection, |w, v| v.put(w));
        w.u32(0);
        w.bool(false);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        let state = Self {
            child: Child::get(r)?,
            phase: Phase::get(r)?,
            selection: r.option(Selection::get)?,
        };
        if r.u32()? != 0 || r.bool()? {
            return Err(malformed("unexpected child answer"));
        }
        Ok(state)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::Serve;

    pub(in crate::launcher) fn serve_fixture(activation: u64, candidate: Option<u64>) -> Serve {
        Serve {
            activation,
            candidate,
        }
    }
}
