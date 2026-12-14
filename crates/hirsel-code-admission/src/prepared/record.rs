use crate::AdmissionError;
use hirsel_core_ids::{ContentHash, DefPath, PackageId};
use hirsel_core_ir::decode::Debit;
use hirsel_core_ir::step_contexts::Summary;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Debits {
    pub members: u64,
    pub slots: u64,
    pub bytes: u64,
    pub depth: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Edge {
    Slot(u32),
    Local(ContentHash),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct Entry {
    pub params: bool,
    pub pack_export: bool,
    pub has_pack_exports: bool,
    pub error_desc: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct Constant {
    pub path: DefPath,
    pub closure: Option<ContentHash>,
    pub value: ContentHash,
    pub object: ContentHash,
    pub object_len: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub enum Bound {
    Internal(u32),
    External(ContentHash),
    Builtin(u32),
    Value(u32),
}

#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct Member {
    pub entry: Entry,
    pub descriptors: Vec<Edge>,
    pub layout: ContentHash,
    pub drops: Vec<Edge>,
    pub sources: Vec<String>,
    pub sites: ContentHash,
    pub requirements: Vec<u16>,
    pub metering: ContentHash,
    pub debits: Debits,
    pub convention: ContentHash,
    pub summary: Summary,
    pub constants: Vec<Constant>,
    pub bindings: Option<Vec<Bound>>,
    pub abi: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Supplier {
    pub package: PackageId,
    pub toolchain: bool,
}

pub const NO_SUPPLIER: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemberRef {
    pub annex: u32,
    pub supplier: u32,
    pub body_len: u64,
    pub annex_len: u64,
}

pub struct MemberRow<'a> {
    pub body: ContentHash,
    pub body_len: u64,
    pub annex: ContentHash,
    pub annex_len: u64,
    pub supplier: Option<&'a PackageId>,
    pub record: Member,
}

pub struct GroupRow {
    pub hash: ContentHash,
    pub len: u64,
    pub members: Vec<ContentHash>,
    pub projection: Vec<ContentHash>,
}

fn put_table(out: &mut Vec<u8>, rows: &[Vec<u8>]) {
    let mut offset = 0u64;
    for row in rows {
        out.extend_from_slice(&offset.to_le_bytes());
        offset += row.len() as u64;
    }
    out.extend_from_slice(&offset.to_le_bytes());
    for row in rows {
        out.extend_from_slice(row);
    }
}

fn put_ordinals(out: &mut Vec<u8>, rows: &[Vec<u32>]) {
    let mut offset = 0u64;
    for row in rows {
        out.extend_from_slice(&offset.to_le_bytes());
        offset += row.len() as u64;
    }
    out.extend_from_slice(&offset.to_le_bytes());
    for ordinal in rows.iter().flatten() {
        out.extend_from_slice(&ordinal.to_le_bytes());
    }
}

/// Encode the canonical library record. Rows are sorted here, so the bytes
/// depend only on their contents.
pub fn encode(
    image: ContentHash,
    compiler: ContentHash,
    target: &str,
    suppliers: &[Supplier],
    mut members: Vec<MemberRow<'_>>,
    mut groups: Vec<GroupRow>,
) -> std::io::Result<Vec<u8>> {
    let invalid = |reason: &str| std::io::Error::other(format!("prepared library {reason}"));
    let mut suppliers = suppliers.to_vec();
    suppliers.sort();
    suppliers.dedup();
    if suppliers.windows(2).any(|w| w[0].package == w[1].package) {
        return Err(invalid("supplier conflict"));
    }
    members.sort_by_key(|row| row.body);
    groups.sort_by_key(|row| row.hash);
    if members.windows(2).any(|w| w[0].body == w[1].body)
        || groups.windows(2).any(|w| w[0].hash == w[1].hash)
    {
        return Err(invalid("duplicate row"));
    }
    let annexes: std::collections::BTreeSet<_> = members.iter().map(|row| row.annex).collect();
    let annexes: Vec<_> = annexes.into_iter().collect();
    let count = |n: usize| u32::try_from(n).map_err(|_| invalid("count"));
    let mut out = super::VERSION.to_le_bytes().to_vec();
    out.extend_from_slice(&image.0);
    out.extend_from_slice(&compiler.0);
    let target_len = u16::try_from(target.len()).map_err(|_| invalid("target"))?;
    out.extend_from_slice(&target_len.to_le_bytes());
    out.extend_from_slice(target.as_bytes());
    for n in [groups.len(), members.len(), annexes.len(), suppliers.len()] {
        out.extend_from_slice(&count(n)?.to_le_bytes());
    }
    for row in &groups {
        out.extend_from_slice(&row.hash.0);
    }
    for row in &members {
        out.extend_from_slice(&row.body.0);
    }
    for annex in &annexes {
        out.extend_from_slice(&annex.0);
    }
    for row in &groups {
        out.extend_from_slice(&row.len.to_le_bytes());
    }
    for row in &members {
        let annex = annexes.binary_search(&row.annex).expect("collected annex");
        let supplier = match row.supplier {
            Some(package) => suppliers
                .binary_search_by(|s| s.package.cmp(package))
                .map_err(|_| invalid("supplier"))?,
            None => NO_SUPPLIER as usize,
        };
        out.extend_from_slice(&count(annex)?.to_le_bytes());
        out.extend_from_slice(&(supplier as u32).to_le_bytes());
        out.extend_from_slice(&row.body_len.to_le_bytes());
        out.extend_from_slice(&row.annex_len.to_le_bytes());
    }
    let rows = suppliers
        .iter()
        .map(hirsel_core_ids::encoding::encode_fixed)
        .collect::<std::io::Result<Vec<_>>>()?;
    put_table(&mut out, &rows);
    let rows = members
        .iter()
        .map(|row| hirsel_core_ids::encoding::encode_fixed(&row.record))
        .collect::<std::io::Result<Vec<_>>>()?;
    put_table(&mut out, &rows);
    let ordinal = |hashes: &[ContentHash], within: &dyn Fn(&ContentHash) -> Option<usize>| {
        hashes
            .iter()
            .map(|hash| {
                within(hash)
                    .ok_or_else(|| invalid("group reference"))
                    .and_then(count)
            })
            .collect::<std::io::Result<Vec<u32>>>()
    };
    let body_at = |hash: &ContentHash| members.binary_search_by_key(hash, |row| row.body).ok();
    let group_at = |hash: &ContentHash| groups.binary_search_by_key(hash, |row| row.hash).ok();
    let refs = groups
        .iter()
        .map(|row| ordinal(&row.members, &body_at))
        .collect::<std::io::Result<Vec<_>>>()?;
    put_ordinals(&mut out, &refs);
    let projections = groups
        .iter()
        .map(|row| {
            let mut at = ordinal(&row.projection, &group_at)?;
            at.sort_unstable();
            at.dedup();
            Ok(at)
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    put_ordinals(&mut out, &projections);
    Ok(out)
}

pub struct Layout {
    pub image: ContentHash,
    pub compiler: ContentHash,
    pub target: String,
    pub groups: Vec<ContentHash>,
    pub bodies: Vec<ContentHash>,
    pub annexes: Vec<ContentHash>,
    pub group_lens: Vec<u64>,
    pub refs: Vec<MemberRef>,
    pub suppliers: Vec<Supplier>,
    pub members: Vec<Member>,
    pub group_members: Vec<Vec<u32>>,
    pub projections: Vec<Vec<u32>>,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

fn malformed() -> AdmissionError {
    AdmissionError::Binding("prepared library layout")
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], AdmissionError> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len());
        let end = end.ok_or_else(malformed)?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u16(&mut self) -> Result<u16, AdmissionError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, AdmissionError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, AdmissionError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn hash(&mut self) -> Result<ContentHash, AdmissionError> {
        Ok(ContentHash(self.take(32)?.try_into().unwrap()))
    }

    fn hashes(&mut self, n: usize, budget: &Debit<'_>) -> Result<Vec<ContentHash>, AdmissionError> {
        let mut out = Vec::new();
        budget.reserve(&mut out, n)?;
        for _ in 0..n {
            out.push(self.hash()?);
        }
        if out.windows(2).any(|w| w[0] >= w[1]) {
            return Err(malformed());
        }
        Ok(out)
    }

    fn offsets(&mut self, n: usize, budget: &Debit<'_>) -> Result<Vec<usize>, AdmissionError> {
        let mut out = Vec::new();
        budget.reserve(&mut out, n + 1)?;
        for _ in 0..=n {
            out.push(usize::try_from(self.u64()?).map_err(|_| malformed())?);
        }
        if out[0] != 0 || out.windows(2).any(|w| w[0] > w[1]) {
            return Err(malformed());
        }
        Ok(out)
    }

    fn table<T: serde::de::DeserializeOwned>(
        &mut self,
        n: usize,
        budget: &Debit<'_>,
    ) -> Result<Vec<T>, AdmissionError> {
        let offsets = self.offsets(n, budget)?;
        let data = self.take(offsets[n])?;
        let mut out = Vec::new();
        budget.reserve(&mut out, n)?;
        for w in offsets.windows(2) {
            budget.check()?;
            out.push(
                hirsel_core_ids::encoding::read_fixed(&data[w[0]..w[1]])
                    .map_err(|_| malformed())?,
            );
        }
        Ok(out)
    }

    fn ordinals(
        &mut self,
        n: usize,
        bound: usize,
        budget: &Debit<'_>,
    ) -> Result<Vec<Vec<u32>>, AdmissionError> {
        let offsets = self.offsets(n, budget)?;
        let data = self.take(offsets[n].checked_mul(4).ok_or_else(malformed)?)?;
        let ordinals = data.as_chunks::<4>().0;
        let mut out = Vec::new();
        budget.reserve(&mut out, n)?;
        for w in offsets.windows(2) {
            let row: Vec<u32> = ordinals[w[0]..w[1]]
                .iter()
                .map(|o| u32::from_le_bytes(*o))
                .collect();
            if row.iter().any(|&o| o as usize >= bound) {
                return Err(malformed());
            }
            out.push(row);
        }
        Ok(out)
    }
}

/// Decode an authenticated record, refusing any row the encoder cannot
/// produce: unsorted or repeated directories, out-of-range ordinals,
/// non-monotone offsets and trailing bytes.
pub fn decode(bytes: &[u8], budget: &Debit<'_>) -> Result<Layout, AdmissionError> {
    let mut c = Cursor { bytes, at: 0 };
    if c.u32()? != super::VERSION {
        return Err(AdmissionError::Unsupported("prepared library version"));
    }
    let image = c.hash()?;
    let compiler = c.hash()?;
    let target_len = usize::from(c.u16()?);
    let target = std::str::from_utf8(c.take(target_len)?)
        .map_err(|_| malformed())?
        .to_owned();
    let mut counts = [0usize; 4];
    for count in &mut counts {
        *count = c.u32()? as usize;
    }
    let [groups, members, annexes, suppliers] = counts;
    let need = |n: usize, width: usize| n.checked_mul(width).ok_or_else(malformed);
    if need(groups, 32 + 8 + 16)? + need(members, 32 + 24 + 8)? + need(annexes, 32)? > bytes.len() {
        return Err(malformed());
    }
    let group_hashes = c.hashes(groups, budget)?;
    let bodies = c.hashes(members, budget)?;
    let annex_hashes = c.hashes(annexes, budget)?;
    let mut group_lens = Vec::new();
    budget.reserve(&mut group_lens, groups)?;
    for _ in 0..groups {
        group_lens.push(c.u64()?);
    }
    let mut refs = Vec::new();
    budget.reserve(&mut refs, members)?;
    for _ in 0..members {
        let row = MemberRef {
            annex: c.u32()?,
            supplier: c.u32()?,
            body_len: c.u64()?,
            annex_len: c.u64()?,
        };
        if row.annex as usize >= annexes
            || (row.supplier != NO_SUPPLIER && row.supplier as usize >= suppliers)
        {
            return Err(malformed());
        }
        refs.push(row);
    }
    let supplier_rows: Vec<Supplier> = c.table(suppliers, budget)?;
    if supplier_rows
        .windows(2)
        .any(|w| w[0].package >= w[1].package)
    {
        return Err(malformed());
    }
    let member_rows: Vec<Member> = c.table(members, budget)?;
    for member in &member_rows {
        let constants = member.constants.len();
        let bound = |b: &Bound| match *b {
            Bound::Internal(at) => (at as usize) < members,
            Bound::Value(at) => (at as usize) < constants,
            Bound::External(_) | Bound::Builtin(_) => true,
        };
        if !member.bindings.iter().flatten().all(bound)
            || member.debits.depth as usize > hirsel_core_ir::decode::NESTING
        {
            return Err(malformed());
        }
    }
    let used: std::collections::BTreeSet<u32> = refs.iter().map(|r| r.annex).collect();
    if used.len() != annexes {
        return Err(malformed());
    }
    let group_members = c.ordinals(groups, members, budget)?;
    let projections = c.ordinals(groups, groups, budget)?;
    for (at, (row, projection)) in group_members.iter().zip(&projections).enumerate() {
        if row.is_empty()
            || projection.windows(2).any(|w| w[0] >= w[1])
            || projection.binary_search(&(at as u32)).is_err()
        {
            return Err(malformed());
        }
    }
    if c.at != bytes.len() {
        return Err(malformed());
    }
    Ok(Layout {
        image,
        compiler,
        target,
        groups: group_hashes,
        bodies,
        annexes: annex_hashes,
        group_lens,
        refs,
        suppliers: supplier_rows,
        members: member_rows,
        group_members,
        projections,
    })
}
