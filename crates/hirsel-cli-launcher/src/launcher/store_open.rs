use super::session::Reader;

pub type StoreId = (u64, u64);
type Error = Box<dyn std::error::Error>;

pub struct CurrentStore {
    pub id: StoreId,
    pub binding: [u8; 32],
    pub n_place: Option<u64>,
    pub claimed: bool,
}

impl CurrentStore {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.is_empty() {
            return Err("the Store reported no activation evidence".into());
        }
        let mut r = Reader::new(bytes);
        let id = (r.u64()?, r.u64()?);
        let binding = r
            .bytes()?
            .try_into()
            .map_err(|_| "store reply has no release identity")?;
        let n_place = match r.u32()? {
            0 => None,
            1 => Some(r.u64()?),
            _ => return Err("invalid Store registration allowance".into()),
        };
        let _ = r.bytes()?;
        if r.u8()? > 1 {
            return Err("invalid store witness".into());
        }
        let claimed = match r.u32()? {
            0 => false,
            1 => {
                let _ = r.u64()?;
                if r.bytes()?.len() != 16 {
                    return Err("invalid store claim holder".into());
                }
                let _attempt = r.bytes()?;
                true
            }
            _ => return Err("invalid store claim".into()),
        };
        if !r.finished() {
            return Err("Malformed: trailing bytes".into());
        }
        Ok(Self {
            id,
            binding,
            n_place,
            claimed,
        })
    }
}

pub(super) struct ServingOpen {
    pub version: Option<u64>,
    pub store: Option<StoreId>,
    pub n_place: u64,
}
