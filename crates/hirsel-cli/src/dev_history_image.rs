use super::*;

pub(crate) struct Block {
    pub(super) level: u8,
    pub(super) stamp: u64,
    pub(super) rows: u64,
    pub(super) payload: Box<[u8]>,
    pub(super) _charge: Option<Charge>,
}

impl Block {
    fn rows(&self) -> RowIter<'_> {
        RowIter {
            data: &self.payload,
        }
    }
}

struct RowIter<'a> {
    data: &'a [u8],
}

impl<'a> Iterator for RowIter<'a> {
    type Item = (&'a [u8], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let mut cursor = Cursor::new(self.data);
        let key = cursor.bytes()?;
        let value = cursor.bytes()?;
        self.data = cursor.rest();
        Some((key, value))
    }
}

pub(crate) struct Collection {
    pub(super) visibility: u8,
    pub(super) id: u32,
    counter_id: u32,
    counter: Box<[u8]>,
    first: u64,
    next: u64,
    catalog_key: Box<[u8]>,
    catalog_record: Box<[u8]>,
    desk: Box<[u8]>,
    pub(super) name: Box<str>,
    pub(super) blocks: Box<[Arc<Block>]>,
}

impl Collection {
    pub(super) fn rows(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.blocks.iter().flat_map(|block| block.rows())
    }

    pub(super) fn metadata(&self) -> Option<DeskCollection> {
        decode(&self.desk).ok()
    }
}

/// One complete logical Store state, owning its full ordered directory.
pub(crate) struct Image {
    pub(super) id: u64,
    pub(super) source: Source,
    pub(super) serial: u64,
    pub(super) branch: u32,
    pub(super) head: u64,
    pub(super) wall_ms: u64,
    pub(super) collections: Box<[Collection]>,
    pub(super) _charge: Option<Charge>,
}

impl Image {
    pub(crate) fn head(&self) -> u64 {
        self.head
    }

    pub(crate) fn wall_ms(&self) -> u64 {
        self.wall_ms
    }

    pub(super) fn named(&self, name: &str) -> Option<&Collection> {
        self.collections.iter().find(|c| &*c.name == name)
    }

    /// The worker form: tag 0 blocks of application collections only.
    pub(crate) fn write_resolved(&self, out: &mut impl Write) -> io::Result<()> {
        let visible = || self.collections.iter().filter(|c| c.visibility == 0);
        out.write_all(&self.source.store.0.to_le_bytes())?;
        out.write_all(&self.source.store.1.to_le_bytes())?;
        out.write_all(&self.branch.to_le_bytes())?;
        out.write_all(&self.head.to_le_bytes())?;
        out.write_all(&self.wall_ms.to_le_bytes())?;
        out.write_all(&(visible().count() as u64).to_le_bytes())?;
        for c in visible() {
            out.write_all(&[c.visibility])?;
            out.write_all(&c.id.to_le_bytes())?;
            out.write_all(&c.counter_id.to_le_bytes())?;
            write_bytes(out, &c.counter)?;
            out.write_all(&c.first.to_le_bytes())?;
            out.write_all(&c.next.to_le_bytes())?;
            write_bytes(out, &c.catalog_key)?;
            write_bytes(out, &c.catalog_record)?;
            out.write_all(&c.desk)?;
            out.write_all(&(c.blocks.len() as u64).to_le_bytes())?;
            for b in &c.blocks {
                out.write_all(&[0, b.level])?;
                out.write_all(&b.stamp.to_le_bytes())?;
                out.write_all(&b.rows.to_le_bytes())?;
                write_bytes(out, &b.payload)?;
            }
        }
        Ok(())
    }

    pub(crate) fn resolved_len(&self) -> u64 {
        let mut n = 44u64;
        for c in self.collections.iter().filter(|c| c.visibility == 0) {
            n += 9 + 4 + c.counter.len() as u64 + 16;
            n += 8 + c.catalog_key.len() as u64 + c.catalog_record.len() as u64;
            n += c.desk.len() as u64 + 8;
            for b in &c.blocks {
                n += 2 + 16 + 4 + b.payload.len() as u64;
            }
        }
        n
    }
}

fn write_bytes(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)
}

pub(super) struct Cursor<'a> {
    data: &'a [u8],
}

impl<'a> Cursor<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data }
    }
    pub(super) fn rest(&self) -> &'a [u8] {
        self.data
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.data.len() < n {
            return None;
        }
        let (head, rest) = self.data.split_at(n);
        self.data = rest;
        Some(head)
    }
    pub(super) fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub(super) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    pub(super) fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn desk(&mut self) -> Option<(&'a [u8], DeskCollection)> {
        let mut reader = Reader::new(self.data, false);
        let parsed = DeskCollection::read(&mut reader).ok()?;
        let used = reader.position();
        Some((self.take(used)?, parsed))
    }
}

fn check_payload<'a>(
    payload: &'a [u8],
    rows: u64,
    mut after: Option<&'a [u8]>,
) -> Option<Option<usize>> {
    let mut cursor = Cursor::new(payload);
    let mut count = 0u64;
    let mut last = None;
    while !cursor.rest().is_empty() {
        let start = payload.len() - cursor.rest().len();
        let key = cursor.bytes()?;
        cursor.bytes()?;
        if after.is_some_and(|previous| previous >= key) {
            return None;
        }
        after = Some(key);
        last = Some(start);
        count += 1;
    }
    (count == rows).then_some(last)
}

fn last_key(block: &Block) -> Option<&[u8]> {
    block.rows().last().map(|(key, _)| key)
}

pub(super) struct Planned<'a> {
    pub(super) visibility: u8,
    id: u32,
    counter_id: u32,
    counter: &'a [u8],
    first: u64,
    next: u64,
    catalog_key: &'a [u8],
    catalog_record: &'a [u8],
    desk: &'a [u8],
    name: String,
    rows: u64,
    pub(super) blocks: Vec<PlannedBlock<'a>>,
}

pub(super) enum PlannedBlock<'a> {
    Data {
        level: u8,
        stamp: u64,
        rows: u64,
        payload: &'a [u8],
    },
    Splice {
        serial: u64,
        collection: u32,
        first: u64,
        count: u64,
    },
}

pub(super) struct Plan<'a> {
    pub(super) store: (u64, u64),
    pub(super) branch: u32,
    pub(super) head: u64,
    pub(super) wall_ms: u64,
    pub(super) collections: Vec<Planned<'a>>,
}

pub(super) fn plan(payload: &[u8]) -> Option<Plan<'_>> {
    let mut c = Cursor::new(payload);
    let store = (c.u64()?, c.u64()?);
    let branch = c.u32()?;
    let head = c.u64()?;
    let wall_ms = c.u64()?;
    let count = c.u64()?;
    if count > payload.len() as u64 / 37 {
        return None;
    }
    let mut collections = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let visibility = c.u8()?;
        if visibility > 1 {
            return None;
        }
        let id = c.u32()?;
        let counter_id = c.u32()?;
        let counter = c.bytes()?;
        let first = c.u64()?;
        let next = c.u64()?;
        let catalog_key = c.bytes()?;
        let catalog_record = c.bytes()?;
        let (desk, parsed) = c.desk()?;
        let blocks = c.u64()?;
        if blocks > c.rest().len() as u64 / 22 {
            return None;
        }
        let mut planned = Vec::with_capacity(blocks as usize);
        for _ in 0..blocks {
            let tag = c.u8()?;
            let level = c.u8()?;
            let stamp = c.u64()?;
            let rows = c.u64()?;
            let body = c.bytes()?;
            planned.push(match tag {
                0 => PlannedBlock::Data {
                    level,
                    stamp,
                    rows,
                    payload: body,
                },
                1 => {
                    let mut s = Cursor::new(body);
                    let block = PlannedBlock::Splice {
                        serial: s.u64()?,
                        collection: s.u32()?,
                        first: s.u64()?,
                        count: s.u64()?,
                    };
                    if !s.rest().is_empty() || stamp == 0 {
                        return None;
                    }
                    block
                }
                _ => return None,
            });
        }
        if collections
            .iter()
            .any(|p: &Planned<'_>| p.id == id || p.name == parsed.name)
        {
            return None;
        }
        collections.push(Planned {
            visibility,
            id,
            counter_id,
            counter,
            first,
            next,
            catalog_key,
            catalog_record,
            desk,
            name: parsed.name,
            rows: parsed.rows,
            blocks: planned,
        });
    }
    c.rest().is_empty().then_some(Plan {
        store,
        branch,
        head,
        wall_ms,
        collections,
    })
}

pub(super) fn directory_cost(plan: &Plan<'_>, slots: &[usize]) -> u64 {
    let mut n = ARC_HEADER + size_of::<Image>() + plan.collections.len() * size_of::<Collection>();
    for (p, slots) in plan.collections.iter().zip(slots) {
        n += p.counter.len() + p.catalog_key.len() + p.catalog_record.len() + p.desk.len();
        n += p.name.len();
        n += slots * size_of::<Arc<Block>>();
    }
    n as u64
}

pub(super) fn block_cost(payload: usize) -> u64 {
    (ARC_HEADER + size_of::<Block>() + payload) as u64
}

pub(super) fn finish(p: Planned<'_>, blocks: Box<[Arc<Block>]>) -> Option<Collection> {
    let mut previous: Option<&[u8]> = None;
    let mut rows = 0u64;
    for block in blocks.iter() {
        check_payload(&block.payload, block.rows, previous)?;
        if let Some(last) = last_key(block) {
            previous = Some(last);
        }
        rows = rows.checked_add(block.rows)?;
    }
    if rows != p.rows {
        return None;
    }
    Some(Collection {
        visibility: p.visibility,
        id: p.id,
        counter_id: p.counter_id,
        counter: p.counter.into(),
        first: p.first,
        next: p.next,
        catalog_key: p.catalog_key.into(),
        catalog_record: p.catalog_record.into(),
        desk: p.desk.into(),
        name: p.name.into(),
        blocks,
    })
}
