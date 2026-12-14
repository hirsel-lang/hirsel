use super::*;
use session::{Reader, Writer, malformed};

pub struct Receipt<'a> {
    pub image_serial: u64,
    pub store_hi: u64,
    pub store_lo: u64,
    pub branch: u32,
    pub head: u64,
    pub activation: u64,
    pub connection: u64,
    pub ordinal: u64,
    pub kind: u8,
    pub position: u64,
    pub entry: &'a [u8],
    pub args: &'a [u8],
    pub issuer: u8,
    pub subject: &'a [u8],
    pub call_version: u64,
    pub at: u64,
    pub seed: u64,
    pub trace: &'a [u8],
    pub outcome: &'a [u8],
}

impl<'a> Receipt<'a> {
    pub fn decode(payload: &'a [u8]) -> io::Result<Self> {
        let mut r = Reader::new(payload);
        let receipt = Self {
            image_serial: r.u64()?,
            store_hi: r.u64()?,
            store_lo: r.u64()?,
            branch: r.u32()?,
            head: r.u64()?,
            activation: r.u64()?,
            connection: r.u64()?,
            ordinal: r.u64()?,
            kind: r.u8()?,
            position: r.u64()?,
            entry: r.slice()?,
            args: r.slice()?,
            issuer: r.u8()?,
            subject: r.slice()?,
            call_version: r.u64()?,
            at: r.u64()?,
            seed: r.u64()?,
            trace: r.slice()?,
            outcome: r.slice()?,
        };
        if !r.finished()
            || receipt.image_serial == 0
            || receipt.activation == 0
            || receipt.connection == 0
            || receipt.ordinal == 0
            || receipt.kind > 3
        {
            return Err(malformed("invalid history receipt"));
        }
        Ok(receipt)
    }
}

pub(super) struct Response<'a> {
    pub status: u8,
    pub open: u64,
    pub serial: u64,
    pub grant: u64,
    pub first: u64,
    pub last: u64,
    pub total: u64,
    pub data: &'a [u8],
}

impl<'a> Response<'a> {
    pub fn read(body: &'a [u8]) -> io::Result<Self> {
        let mut r = Reader::new(body);
        let response = Self {
            status: r.u8()?,
            open: r.u64()?,
            serial: r.u64()?,
            grant: r.u64()?,
            first: r.u64()?,
            last: r.u64()?,
            total: r.u64()?,
            data: r.slice()?,
        };
        if !r.finished() || body.len() > MAX_RESPONSE {
            return Err(malformed("invalid history response"));
        }
        Ok(response)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Grant,
    Status,
    Fetch,
    Ack,
    Close,
}

impl Route {
    pub(super) fn command(&self, op: Op) -> HostCommand {
        let (tag, value, offset) = match op {
            Op::Grant => (0, self.grant, 0),
            Op::Status => (1, 0, 0),
            Op::Fetch => (2, self.fetch_size(), self.prefix.offset),
            Op::Ack => (3, self.prefix.total, self.prefix.last),
            Op::Close => (4, 0, 0),
        };
        let mut body = Writer(Vec::with_capacity(65));
        let scope = self.source.scope;
        body.u64(scope.session);
        body.u64(scope.member);
        body.u64(scope.epoch);
        body.u64(self.source.open);
        body.u64(self.activation);
        body.u64(SERIAL);
        body.0.push(tag);
        body.u64(value);
        body.u64(offset);
        HostCommand::History(self.ask, session::DeskAsker::Operator, body.0)
    }
}
