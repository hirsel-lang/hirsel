use super::*;

impl State {
    fn open_index(&mut self, source: Source) -> Option<usize> {
        if let Some(index) = self
            .opens
            .items
            .iter()
            .position(|o| o.source.open == source.open)
        {
            if self.opens.items[index].source != source {
                self.break_open(index);
            }
            return Some(index);
        }
        if source.scope.epoch != self.epoch {
            return None;
        }
        let budget = self.budget.clone()?;
        loop {
            if self.opens.room(&budget, 1) {
                break;
            }
            if !self.evict(Instant::now(), &[]) {
                return None;
            }
        }
        self.opens.items.push(Open {
            source,
            prefix: (0, 0, 0),
            expect: 0,
            partial: None,
            last: 0,
            broken: false,
        });
        Some(self.opens.items.len() - 1)
    }

    fn break_open(&mut self, index: usize) {
        let open = &mut self.opens.items[index];
        if open.broken {
            return;
        }
        open.broken = true;
        open.partial = None;
        let source = open.source;
        self.gap(source, None, wall_now());
    }

    fn accept(&mut self, index: usize, frame: Frame<'_>, now: Instant) {
        let prefix = (frame.first, frame.last, frame.total);
        let open = &mut self.opens.items[index];
        if open.broken {
            return;
        }
        if frame.offset == 0 {
            open.partial = None;
            open.prefix = prefix;
            open.expect = 0;
        }
        let end = frame.offset.checked_add(frame.data.len() as u64);
        if open.prefix != prefix
            || open.expect != frame.offset
            || end.is_none_or(|e| e > frame.total)
        {
            return self.break_open(index);
        }
        open.expect = end.unwrap_or_default();
        let mut data = frame.data;
        while !data.is_empty() {
            data = self.consume(index, data, now);
            if self.opens.items[index].broken {
                return;
            }
        }
        let open = &self.opens.items[index];
        if open.expect == frame.total && open.partial.is_some() {
            self.break_open(index);
        }
    }

    fn consume<'a>(&mut self, index: usize, data: &'a [u8], now: Instant) -> &'a [u8] {
        if self.opens.items[index].partial.is_none() {
            if data.len() >= LENGTH {
                let length = u64::from_le_bytes(data[..LENGTH].try_into().unwrap());
                if length < 9 {
                    self.break_open(index);
                    return &[];
                }
                if let Some(end) = usize::try_from(length)
                    .ok()
                    .and_then(|l| l.checked_add(LENGTH))
                    && end <= data.len()
                {
                    self.record(index, &data[LENGTH..end], now);
                    return &data[end..];
                }
            }
            self.opens.items[index].partial = Some(Partial {
                length: [0; LENGTH],
                have: 0,
                body: None,
                need: 0,
            });
        }
        let partial = self.opens.items[index].partial.as_mut().unwrap();
        let mut data = data;
        if partial.have < LENGTH {
            let n = (LENGTH - partial.have).min(data.len());
            partial.length[partial.have..partial.have + n].copy_from_slice(&data[..n]);
            partial.have += n;
            data = &data[n..];
            if partial.have < LENGTH {
                return data;
            }
            let length = u64::from_le_bytes(partial.length);
            let Some(need) = usize::try_from(length).ok().filter(|&n| n >= 9) else {
                self.break_open(index);
                return &[];
            };
            partial.need = need;
            let charge = self.reserve(need as u64, now, &[]);
            let partial = self.opens.items[index].partial.as_mut().unwrap();
            partial.body = charge.map(|charge| (Vec::with_capacity(need), charge));
            if partial.body.is_none() {
                let source = self.opens.items[index].source;
                self.gap(source, None, wall_now());
            }
        }
        let partial = self.opens.items[index].partial.as_mut().unwrap();
        let held = partial.have - LENGTH;
        let n = (partial.need - held).min(data.len());
        if let Some((body, _)) = partial.body.as_mut() {
            body.extend_from_slice(&data[..n]);
        }
        partial.have += n;
        let rest = &data[n..];
        if partial.have - LENGTH == partial.need {
            let done = self.opens.items[index].partial.take().unwrap();
            if let Some((body, _charge)) = done.body {
                self.record(index, &body, now);
            }
        }
        rest
    }

    fn record(&mut self, index: usize, body: &[u8], now: Instant) {
        let serial = u64::from_le_bytes(body[..8].try_into().unwrap());
        let kind = body[8];
        let payload = &body[9..];
        let open = &self.opens.items[index];
        let source = open.source;
        if serial <= open.last {
            return;
        }
        if serial < open.prefix.0 || serial > open.prefix.1 {
            self.break_open(index);
            return;
        }
        self.opens.items[index].last = serial;
        match kind {
            IMAGE => {
                if !self.image(source, serial, payload, now) {
                    let (branch, wall) = plan_identity(payload);
                    self.gap(source, branch, wall.unwrap_or_else(wall_now));
                }
            }
            RECEIPT => self.receive(source, payload, now),
            GAP => {
                if payload.len() == 21 {
                    let branch = u32::from_le_bytes(payload[..4].try_into().unwrap());
                    let wall = u64::from_le_bytes(payload[12..20].try_into().unwrap());
                    self.gap(source, Some(branch), wall);
                } else {
                    self.break_open(index);
                }
            }
            _ => self.break_open(index),
        }
    }

    fn source_image(&self, source: Source, serial: u64) -> Option<Arc<Image>> {
        self.entries
            .items
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::Image(image) if image.source == source && image.serial == serial => {
                    Some(Arc::clone(image))
                }
                _ => None,
            })
    }

    fn intern(&self, source: Source, level: u8, stamp: u64, payload: &[u8]) -> Option<Arc<Block>> {
        self.entries
            .items
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::Image(image)
                    if image.source.scope == source.scope && image.source.store == source.store =>
                {
                    image.collections.iter().find_map(|c| {
                        c.blocks
                            .iter()
                            .find(|b| {
                                b.level == level && b.stamp == stamp && *b.payload == *payload
                            })
                            .cloned()
                    })
                }
                _ => None,
            })
    }

    fn image(&mut self, source: Source, serial: u64, payload: &[u8], now: Instant) -> bool {
        let Some(plan) = plan(payload) else {
            return false;
        };
        if plan.store != source.store {
            return false;
        }
        let mut keep = Vec::new();
        let mut slots = Vec::with_capacity(plan.collections.len());
        for p in &plan.collections {
            let mut n = 0usize;
            for b in &p.blocks {
                let PlannedBlock::Splice {
                    serial: from,
                    collection,
                    first,
                    count,
                } = *b
                else {
                    n += 1;
                    continue;
                };
                if from >= serial {
                    return false;
                }
                let Some(image) = self.source_image(source, from) else {
                    return false;
                };
                let Some(spliced) = image.collections.iter().find(|c| c.id == collection) else {
                    return false;
                };
                if first
                    .checked_add(count)
                    .is_none_or(|end| end > spliced.blocks.len() as u64)
                {
                    return false;
                }
                n += count as usize;
                if !keep.contains(&image.id) {
                    keep.push(image.id);
                }
            }
            slots.push(n);
        }
        if !self.entry_room(now, &keep) {
            return false;
        }
        let Some(directory) = self.reserve(directory_cost(&plan, &slots), now, &keep) else {
            return false;
        };
        let mut collections = Vec::with_capacity(plan.collections.len());
        for (p, slots) in plan.collections.into_iter().zip(slots) {
            let mut blocks: Vec<Arc<Block>> = Vec::with_capacity(slots);
            for b in &p.blocks {
                match *b {
                    PlannedBlock::Data {
                        level,
                        stamp,
                        rows,
                        payload,
                    } => {
                        if let Some(shared) = self.intern(source, level, stamp, payload) {
                            blocks.push(shared);
                            continue;
                        }
                        let Some(charge) = self.reserve(block_cost(payload.len()), now, &keep)
                        else {
                            return false;
                        };
                        blocks.push(Arc::new(Block {
                            level,
                            stamp,
                            rows,
                            payload: payload.into(),
                            _charge: Some(charge),
                        }));
                    }
                    PlannedBlock::Splice {
                        serial: from,
                        collection,
                        first,
                        count,
                    } => {
                        let Some(image) = self.source_image(source, from) else {
                            return false;
                        };
                        let Some(spliced) = image.collections.iter().find(|c| c.id == collection)
                        else {
                            return false;
                        };
                        if spliced.visibility != p.visibility {
                            return false;
                        }
                        let (Some(end), Ok(first)) =
                            (first.checked_add(count), usize::try_from(first))
                        else {
                            return false;
                        };
                        let Some(range) = usize::try_from(end)
                            .ok()
                            .and_then(|end| spliced.blocks.get(first..end))
                        else {
                            return false;
                        };
                        blocks.extend(range.iter().cloned());
                    }
                }
            }
            let Some(collection) = finish(p, blocks.into()) else {
                return false;
            };
            collections.push(collection);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.items.push_back(Entry::Image(Arc::new(Image {
            id,
            source,
            serial,
            branch: plan.branch,
            head: plan.head,
            wall_ms: plan.wall_ms,
            collections: collections.into(),
            _charge: Some(directory),
        })));
        true
    }

    fn receive(&mut self, source: Source, payload: &[u8], now: Instant) {
        let Ok(receipt) = Receipt::decode(payload) else {
            return;
        };
        let Some(image) = self.source_image(source, receipt.image_serial) else {
            return;
        };
        if (receipt.store_hi, receipt.store_lo) != source.store
            || receipt.branch != image.branch
            || receipt.head != image.head
        {
            return;
        }
        let key = (source.open, receipt.connection, receipt.ordinal);
        if let Some(existing) = self
            .receipts
            .items
            .iter()
            .find(|r| (r.open, r.connection, r.ordinal) == key)
        {
            existing.ambiguous.store(true, Relaxed);
            return;
        }
        let Some(budget) = self.budget.clone() else {
            return;
        };
        loop {
            if self.receipts.room(&budget, 1) {
                break;
            }
            if !self.evict(now, &[image.id]) {
                return;
            }
        }
        let Some(charge) = self.reserve(
            (ARC_HEADER + size_of::<StoredReceipt>() + payload.len()) as u64,
            now,
            &[image.id],
        ) else {
            return;
        };
        let stored = Arc::new(StoredReceipt {
            open: source.open,
            connection: receipt.connection,
            ordinal: receipt.ordinal,
            image: image.id,
            epoch: source.scope.epoch,
            ambiguous: AtomicBool::new(false),
            payload: payload.into(),
            _charge: charge,
        });
        if self.entries.items.iter().any(|e| e.id() == image.id) {
            self.receipts.items.push(stored);
        }
    }
}

fn plan_identity(payload: &[u8]) -> (Option<u32>, Option<u64>) {
    let branch = payload
        .get(16..20)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let wall = payload
        .get(28..36)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    (branch, wall)
}

struct Planned<'a> {
    visibility: u8,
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
    blocks: Vec<PlannedBlock<'a>>,
}

enum PlannedBlock<'a> {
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

struct Plan<'a> {
    store: (u64, u64),
    branch: u32,
    head: u64,
    wall_ms: u64,
    collections: Vec<Planned<'a>>,
}

fn plan(payload: &[u8]) -> Option<Plan<'_>> {
    let mut input = Vec::with_capacity(1 + payload.len());
    input.push(0);
    input.extend_from_slice(payload);
    let reply = run_image_worker(input)?;
    let (&0, mut rest) = reply.split_first()? else {
        return None;
    };
    fn take<'b>(r: &mut &'b [u8], n: usize) -> Option<&'b [u8]> {
        let (head, tail) = r.split_at_checked(n)?;
        *r = tail;
        Some(head)
    }
    let u8_ = |r: &mut &[u8]| Some(take(r, 1)?[0]);
    let u32_ = |r: &mut &[u8]| Some(u32::from_le_bytes(take(r, 4)?.try_into().ok()?));
    let u64_ = |r: &mut &[u8]| Some(u64::from_le_bytes(take(r, 8)?.try_into().ok()?));
    let span = |r: &mut &[u8]| -> Option<&[u8]> {
        let off = usize::try_from(u64_(r)?).ok()?;
        let len = usize::try_from(u64_(r)?).ok()?;
        payload.get(off..off.checked_add(len)?)
    };
    let store = (u64_(&mut rest)?, u64_(&mut rest)?);
    let branch = u32_(&mut rest)?;
    let head = u64_(&mut rest)?;
    let wall_ms = u64_(&mut rest)?;
    let count = usize::try_from(u64_(&mut rest)?).ok()?;
    let mut collections = Vec::with_capacity(count);
    for _ in 0..count {
        let (visibility, id, counter_id) = (u8_(&mut rest)?, u32_(&mut rest)?, u32_(&mut rest)?);
        let counter = span(&mut rest)?;
        let (first, next) = (u64_(&mut rest)?, u64_(&mut rest)?);
        let (catalog_key, catalog_record, desk) =
            (span(&mut rest)?, span(&mut rest)?, span(&mut rest)?);
        let name_len = usize::try_from(u64_(&mut rest)?).ok()?;
        let name = std::str::from_utf8(take(&mut rest, name_len)?)
            .ok()?
            .to_owned();
        let (rows, block_count) = (u64_(&mut rest)?, usize::try_from(u64_(&mut rest)?).ok()?);
        let mut blocks = Vec::with_capacity(block_count);
        for _ in 0..block_count {
            blocks.push(match u8_(&mut rest)? {
                0 => PlannedBlock::Data {
                    level: u8_(&mut rest)?,
                    stamp: u64_(&mut rest)?,
                    rows: u64_(&mut rest)?,
                    payload: span(&mut rest)?,
                },
                1 => PlannedBlock::Splice {
                    serial: u64_(&mut rest)?,
                    collection: u32_(&mut rest)?,
                    first: u64_(&mut rest)?,
                    count: u64_(&mut rest)?,
                },
                _ => return None,
            });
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
            name,
            rows,
            blocks,
        });
    }
    rest.is_empty().then_some(Plan {
        store,
        branch,
        head,
        wall_ms,
        collections,
    })
}

fn directory_cost(plan: &Plan<'_>, slots: &[usize]) -> u64 {
    let mut n = ARC_HEADER + size_of::<Image>() + plan.collections.len() * size_of::<Collection>();
    for (p, slots) in plan.collections.iter().zip(slots) {
        n += p.counter.len()
            + p.catalog_key.len()
            + p.catalog_record.len()
            + p.desk.len()
            + p.name.len()
            + slots * size_of::<Arc<Block>>();
    }
    n as u64
}

fn block_cost(payload: usize) -> u64 {
    (ARC_HEADER + size_of::<Block>() + payload) as u64
}

fn finish(p: Planned<'_>, blocks: Box<[Arc<Block>]>) -> Option<Collection> {
    let mut input = vec![1u8];
    input.extend_from_slice(&p.rows.to_le_bytes());
    input.extend_from_slice(&(blocks.len() as u64).to_le_bytes());
    for block in blocks.iter() {
        input.extend_from_slice(&block.rows.to_le_bytes());
        push_framed(&mut input, &block.payload);
    }
    if run_image_worker(input)?.as_slice() != [0] {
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

impl Ledger for DevHistory {
    fn scope(&self, member: &str, _store: (u64, u64)) -> Option<Scope> {
        let mut state = self.lock();
        let id = match state.members.iter().find(|(n, _)| &**n == member) {
            Some((_, id)) => *id,
            None => {
                let id = state.members.len() as u64 + 1;
                state.members.push((member.into(), id));
                id
            }
        };
        Some(Scope {
            session: self.session,
            member: id,
            epoch: state.epoch,
        })
    }

    fn frame(&self, source: Source, frame: Frame<'_>, budget: &Budget) {
        if source.scope.session != self.session {
            return;
        }
        let mut state = self.lock();
        state.budget.get_or_insert_with(|| budget.clone());
        let Some(index) = state.open_index(source) else {
            return;
        };
        state.accept(index, frame, Instant::now());
    }

    fn gap(&self, source: Source) {
        if source.scope.session != self.session {
            return;
        }
        let mut state = self.lock();
        if state.budget.is_some() {
            state.gap(source, None, wall_now());
        }
    }

    fn closed(&self, source: Source) {
        let mut state = self.lock();
        state
            .opens
            .items
            .retain(|open| open.source.open != source.open);
        state.claims.items.retain(|&(open, _)| open != source.open);
    }
}
