use super::{Reader, Wire, Writer, malformed};
use hirsel_core_ids::launch::SupervisionEvidence;
use std::io;

pub(super) fn digest(r: &mut Reader<'_>) -> io::Result<[u8; 32]> {
    r.slice()?
        .try_into()
        .map_err(|_| malformed("execution digest"))
}

/// Catalog approval received on the private command stream, never from a Place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutionPin {
    pub namespace: Vec<u8>,
    pub original: (u64, u64),
    pub creation: [u8; 32],
    pub all_inside: [u8; 32],
    pub authority: [u8; 32],
    pub nonce: [u8; 32],
}

impl ExecutionPin {
    pub(in crate::launcher) fn policy(&self, w: &mut Writer) {
        w.bytes(&self.namespace);
        w.u64(self.original.0);
        w.u64(self.original.1);
        w.bytes(&self.creation);
        w.bytes(&self.all_inside);
        w.bytes(&self.authority);
    }
}

impl Wire for ExecutionPin {
    fn put(&self, w: &mut Writer) {
        self.policy(w);
        w.bytes(&self.nonce);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        let pin = Self {
            namespace: r.bytes()?,
            original: (r.u64()?, r.u64()?),
            creation: digest(r)?,
            all_inside: digest(r)?,
            authority: digest(r)?,
            nonce: digest(r)?,
        };
        if pin.namespace.is_empty()
            || pin.original == (0, 0)
            || pin.nonce == [0; 32]
            || pin.authority == [0; 32]
            || pin.all_inside == [0; 32]
            || pin.creation == [0; 32]
        {
            return Err(malformed("execution pin"));
        }
        Ok(pin)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutionOpening {
    pub term: SupervisionEvidence,
    pub store_id: (u64, u64),
    pub branch: u32,
    pub version: u64,
    pub activation: u64,
    pub binding: [u8; 32],
    pub release: [u8; 32],
    pub executable: [u8; 32],
    pub nonce: [u8; 32],
}

impl Wire for ExecutionOpening {
    fn put(&self, w: &mut Writer) {
        let term = &self.term;
        w.u64(term.domain.0);
        w.u64(term.domain.1);
        w.bytes(term.group.as_bytes());
        w.u64(term.incarnation);
        w.u64(term.generation);
        w.bool(term.prior_retired);
        w.u64(self.store_id.0);
        w.u64(self.store_id.1);
        w.u32(self.branch);
        w.u64(self.version);
        w.u64(self.activation);
        w.bytes(&self.binding);
        w.bytes(&self.release);
        w.bytes(&self.executable);
        w.bytes(&self.nonce);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            term: SupervisionEvidence {
                domain: (r.u64()?, r.u64()?),
                group: r.string()?,
                incarnation: r.u64()?,
                generation: r.u64()?,
                prior_retired: r.bool()?,
            },
            store_id: (r.u64()?, r.u64()?),
            branch: r.u32()?,
            version: r.u64()?,
            activation: r.u64()?,
            binding: digest(r)?,
            release: digest(r)?,
            executable: digest(r)?,
            nonce: digest(r)?,
        })
    }
}
