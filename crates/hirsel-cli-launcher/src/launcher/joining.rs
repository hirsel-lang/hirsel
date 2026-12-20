use serde::{Deserialize, Serialize};
use std::fs::File;
use std::net::SocketAddr;
use std::path::Path;

type Error = Box<dyn std::error::Error>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Enrollment {
    invitation: [u8; 32],
    pub(super) listen: SocketAddr,
    request: Vec<u8>,
}

impl Enrollment {
    pub(super) fn read(state: &Path) -> Result<Self, Error> {
        Ok(serde_json::from_reader(File::open(
            state.join("fleet/enrollment"),
        )?)?)
    }

    #[cfg(test)]
    pub(super) fn apply(&self, conn: &mut crate::operator::Connection) -> Result<(), Error> {
        use super::session::Wire;
        use crate::operator::{Answer, Ask};

        let request = Ask::decode(&self.request)?;
        let Ask::Enroll(id, ref seed, _, _) = request else {
            return Err("invalid stored Fleet enrollment".into());
        };
        conn.send(&request)?;
        match conn.recv()? {
            Some(Answer::Node(node))
                if node.enrolled == Some(id)
                    && node.seed.as_ref().is_some_and(|pinned| {
                        pinned.controller == seed.controller
                            && pinned.fleet_key == seed.fleet_key
                            && pinned.bucket == seed.bucket
                    }) =>
            {
                Ok(())
            }
            _ => Err("host catalog refused the Fleet enrollment".into()),
        }
    }
}
