use hirsel_core_ids::{hex, sha256::Sha256Writer};
use hirsel_core_layout::Target;
use std::collections::BTreeMap;
use std::io::Write;

pub const AUTHORITY: &str = include_str!("../../../../core/core/protected.authority");
pub const RECEIPTS: &str = include_str!("../../../../core/core/protected.qualified");
pub type Digest = [u8; 32];
pub type Tuple<'a> = [&'a str; 4];
pub const EVAL: Tuple<'static> = ["eval", "coreir", "portable", "interpreted"];

pub fn sha256(bytes: &[u8]) -> Digest {
    let mut hash = Sha256Writer::default();
    hash.write_all(bytes).unwrap();
    hash.finish()
}

pub fn contract_id(semantics: &str) -> Digest {
    let mut hash = Sha256Writer::default();
    hash.write_all(b"hirsel.protected-contract.v2\0").unwrap();
    hash.write_all(semantics.as_bytes()).unwrap();
    hash.finish()
}

pub fn check_tuple(tuple: Tuple<'_>) -> Result<(), &'static str> {
    let [engine, triple, cpu, profile] = tuple;
    if tuple == EVAL
        || matches!(engine, "cranelift" | "llvm")
            && matches!(profile, "dev" | "speed" | "size")
            && Target::from_triple(triple).is_some_and(|t| t.cpu() == cpu)
    {
        Ok(())
    } else {
        Err("invalid protected qualification target")
    }
}

pub struct Evidence<'a>(BTreeMap<(Digest, Digest, Tuple<'a>), Digest>);

impl<'a> Evidence<'a> {
    pub fn parse(authority: &str, receipts: &'a str) -> Result<Self, &'static str> {
        let mut rows = BTreeMap::new();

        let inventory = hex::encode(&sha256(authority.as_bytes()));
        let mut ids = std::collections::BTreeSet::new();
        let bad = "invalid protected contract inventory";
        for line in authority.strip_suffix('\n').ok_or(bad)?.split('\n') {
            let (id, semantics) = line.split_once(' ').ok_or(bad)?;
            let id = hex::decode_lower_32(id).ok_or(bad)?;
            if !semantics.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                || semantics.split(' ').any(str::is_empty)
                || id != contract_id(semantics)
                || ids.last().is_some_and(|last| last >= &id)
                || !ids.insert(id)
            {
                return Err(bad);
            }
        }
        if receipts.is_empty() {
            return Ok(Self(rows));
        }
        let bad = "invalid protected qualification";
        for line in receipts.strip_suffix('\n').ok_or(bad)?.split('\n') {
            let fields: Vec<_> = line.splitn(9, ' ').collect();
            let [
                id,
                implementation,
                engine,
                triple,
                cpu,
                profile,
                digest,
                current,
            ] = fields.as_slice()
            else {
                return Err(bad);
            };
            let tuple = [*engine, *triple, *cpu, *profile];
            check_tuple(tuple)?;
            let id = hex::decode_lower_32(id).ok_or(bad)?;
            let implementation = hex::decode_lower_32(implementation).ok_or(bad)?;
            let digest = hex::decode_lower_32(digest).ok_or(bad)?;
            if *current != inventory
                || !ids.contains(&id)
                || rows.insert((id, implementation, tuple), digest).is_some()
            {
                return Err(bad);
            }
        }
        Ok(Self(rows))
    }
    pub fn admits(&self, row: &[u8], tuple: Tuple<'_>, digest: Digest) -> bool {
        if row.len() != 160 || row[88..96] != [0; 8] {
            return false;
        }
        let id = row[96..128].try_into().unwrap();
        let implementation = row[128..160].try_into().unwrap();
        self.0.get(&(id, implementation, tuple)) == Some(&digest)
    }
}

impl Evidence<'_> {
    pub fn has_native(&self, row: &[u8]) -> bool {
        row.len() == 160
            && self.0.keys().any(|(id, implementation, tuple)| {
                *tuple != EVAL && id[..] == row[96..128] && implementation[..] == row[128..]
            })
    }
}
