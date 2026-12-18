use crate::{CheckLibraryCaps, Limit, Refusal, grant::Reply};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Reader<'a>(pub &'a [u8]);

pub fn invalid() -> Refusal {
    Refusal::Rejected("invalid workspace request".into())
}

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Refusal> {
        let (part, rest) = self.0.split_at_checked(n).ok_or_else(invalid)?;
        self.0 = rest;
        Ok(part)
    }
    pub fn byte(&mut self) -> Result<u8, Refusal> {
        Ok(self.take(1)?[0])
    }
    pub fn count(&mut self) -> Result<usize, Refusal> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    pub fn word(&mut self) -> Result<u64, Refusal> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn bytes(&mut self) -> Result<&'a [u8], Refusal> {
        let n = self.count()?;
        self.take(n)
    }
    pub fn component(&mut self) -> Result<&'a [u8], Refusal> {
        let n = self.word()?;
        self.take(n.try_into().map_err(|_| invalid())?)
    }
    pub fn text(&mut self) -> Result<&'a str, Refusal> {
        std::str::from_utf8(self.bytes()?).map_err(|_| invalid())
    }
    pub fn finish(self) -> Result<(), Refusal> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        }
    }
}

#[derive(Default)]
pub struct Dependents<T: Ord>(BTreeMap<T, Vec<T>>);

impl<T: Ord + Clone> Dependents<T> {
    pub fn record(&mut self, caller: T, callee: T) {
        self.0.entry(callee).or_default().push(caller);
    }

    pub fn search<E>(
        &self,
        definition: T,
        transitive: bool,
        mut check: impl FnMut() -> Result<(), E>,
    ) -> Result<BTreeSet<T>, E> {
        let mut pending = vec![definition.clone()];
        let mut found = BTreeSet::new();
        while let Some(next) = pending.pop() {
            for caller in self.0.get(&next).into_iter().flatten() {
                check()?;
                if *caller != definition && found.insert(caller.clone()) && transitive {
                    pending.push(caller.clone());
                }
            }
        }
        Ok(found)
    }
}

fn thread_time() -> Result<Duration, Refusal> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock writes one timespec to the supplied storage.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) } != 0 {
        return Err(Refusal::Internal(
            "cannot measure compiler query CPU time".into(),
        ));
    }
    Ok(Duration::new(time.tv_sec as u64, time.tv_nsec as u32))
}

struct Budget<'a> {
    cancelled: &'a AtomicBool,
    start: Instant,
    cpu: Duration,
    caps: CheckLibraryCaps,
    remaining: u64,
    rows: u64,
}

impl Budget<'_> {
    fn charge(&mut self, bytes: u64) -> Result<(), Refusal> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Refusal::Unavailable("cancelled".into()));
        }
        let elapsed = self.start.elapsed();
        if elapsed.as_millis() >= u128::from(self.caps.wall_ms) {
            return Err(Refusal::Limit(Limit::Wall));
        }
        let cpu_limit = Duration::from_secs(self.caps.cpu_seconds);
        if elapsed >= cpu_limit && thread_time()?.saturating_sub(self.cpu) >= cpu_limit {
            return Err(Refusal::Limit(Limit::Cpu));
        }
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or(Refusal::Limit(Limit::Memory))?;
        Ok(())
    }

    fn emit(&mut self, n: usize) -> Result<(), Refusal> {
        self.rows = self
            .rows
            .checked_sub(n as u64)
            .ok_or(Refusal::Limit(Limit::Output))?;
        Ok(())
    }
}

pub fn query(input: &[u8], caps: CheckLibraryCaps, cancelled: &AtomicBool) -> (u64, Vec<u8>) {
    respond(input, caps, cancelled, |_, bytes| Ok(bytes))
}

pub fn complete(
    input: &[u8],
    caps: CheckLibraryCaps,
    cancelled: &AtomicBool,
    worker: impl FnOnce() -> (u64, Vec<u8>),
) -> (u64, Vec<u8>) {
    respond(input, caps, cancelled, |budget, mut bytes| {
        let (tag, rows) = worker();
        if tag != 0 {
            return Err((tag, rows));
        }
        let fail = |error| crate::grant::refusal(error);
        let distinct = labels(&rows, budget).map_err(fail)?;
        budget.emit(distinct).map_err(fail)?;
        bytes.truncate(bytes.len() - 4);
        if (bytes.len() + rows.len()) as u64 > caps.output_bytes {
            return Err(fail(Refusal::Limit(Limit::Output)));
        }
        bytes.extend(rows);
        Ok(bytes)
    })
}

/// Rows name each label once after selection, so the row cap counts distinct labels.
fn labels(rows: &[u8], budget: &mut Budget<'_>) -> Result<usize, Refusal> {
    let mut rows = Reader(rows);
    let mut seen = BTreeSet::new();
    for _ in 0..rows.count()? {
        let label = rows.text()?;
        budget.charge(label.len() as u64)?;
        seen.insert(label);
        rows.text()?;
        rows.byte()?;
        for _ in 0..2 {
            if rows.byte()? != 0 {
                rows.text()?;
            }
        }
        rows.take(8)?;
    }
    rows.finish()?;
    Ok(seen.len())
}

fn respond(
    input: &[u8],
    caps: CheckLibraryCaps,
    cancelled: &AtomicBool,
    finish: impl FnOnce(&mut Budget<'_>, Vec<u8>) -> Result<Vec<u8>, (u64, Vec<u8>)>,
) -> (u64, Vec<u8>) {
    let start = Instant::now();
    let cpu = match thread_time() {
        Ok(cpu) => cpu,
        Err(error) => return crate::grant::refusal(error),
    };
    let mut budget = Budget {
        cancelled,
        start,
        cpu,
        caps,
        remaining: caps.memory_bytes,
        rows: 0,
    };
    let reply = match answer(input, &mut budget).and_then(|bytes| budget.charge(0).map(|()| bytes))
    {
        Ok(bytes) => finish(&mut budget, bytes),
        Err(Refusal::Unavailable(_)) => Err((16, Vec::new())),
        Err(error) => Err(crate::grant::refusal(error)),
    };
    if cancelled.load(Ordering::Acquire) {
        return (15, Vec::new());
    }
    reply.map_or_else(|reply| reply, |bytes| (0, bytes))
}

fn answer(input: &[u8], budget: &mut Budget<'_>) -> Result<Vec<u8>, Refusal> {
    budget.charge(0)?;
    let mut request = Reader(input.strip_prefix(b"HIRSELWS").ok_or_else(invalid)?);
    let frame = request.byte()?;
    let bytes = request.component()?;
    let kind = request.byte()?;
    let selector = std::str::from_utf8(request.component()?).map_err(|_| invalid())?;
    let unqualified = !selector.contains('@');
    let offset = request.word()?;
    budget.rows = request.word()?;
    request.finish()?;
    if bytes.len() as u64 > budget.caps.output_bytes
        || selector.len() as u64 > budget.caps.max_raw_content_bytes
    {
        return Err(Refusal::Limit(Limit::Input));
    }
    let at_offset = matches!(kind, 1 | 6);
    if !matches!((frame, kind), (2, 0..=5) | (3, 6))
        || (kind == 0) != selector.is_empty()
        || !at_offset && offset != 0
    {
        return Err(invalid());
    }
    let mut state = Reader(bytes);
    let mut out = Reply {
        bytes: Vec::new(),
        limit: budget.caps.output_bytes as usize,
    };
    out.text(
        state
            .text()
            .map_err(|_| Refusal::Unavailable("evicted".into()))?,
    )?;
    out.text(state.text()?)?;
    out.write(&[state.byte()?])?;
    out.text(state.text()?)?;
    let count = state.count()?;
    if count == 0 || count > budget.caps.max_packages {
        return Err(invalid());
    }
    out.count(count)?;
    let mut facts = Vec::new();
    let mut selected = None;
    let mut ambiguous = false;
    let mut valid_offset = false;
    let mut graph = Dependents::default();
    for _ in 0..count {
        budget.charge(64)?;
        let directory = state.text()?;
        out.text(directory)?;
        for _ in 0..state.count()? {
            budget.charge(0)?;
            let path = state.text()?;
            let source = state.bytes()?;
            if at_offset && path == selector {
                valid_offset |=
                    std::str::from_utf8(source).is_ok_and(|s| s.is_char_boundary(offset as usize));
            }
        }
        state.text()?;
        let mut member = Reader(state.bytes()?);
        out.text(member.text()?)?;
        out.write(&[member.byte()?])?;
        out.text(member.text()?)?;
        let report = member.bytes()?;
        if kind == 0 {
            let mut rows = Reader(report);
            rows.word()?;
            budget.emit(rows.count()?)?;
            out.write(report)?;
        } else {
            out.write(&[0; 20])?;
        }
        if matches!(kind, 0 | 6) {
            continue;
        }
        facts.push(member);
        for _ in 0..member.count()? {
            budget.charge(0)?;
            let name = member.text()?;
            let path = member.text()?;
            let start = member.count()? as u64;
            let end = member.count()? as u64;
            let declaration = member.byte()? != 0;
            let matches = if kind == 1 {
                path == selector && start <= offset && offset < end
            } else {
                declaration
                    && (name == selector
                        || unqualified
                            && name
                                .strip_suffix(selector)
                                .is_some_and(|p| p.ends_with('/')))
            };
            if matches
                && selected
                    .replace(name)
                    .is_some_and(|old| old != name || kind != 1)
            {
                ambiguous = true;
            }
        }
        if matches!(kind, 3 | 4) {
            for _ in 0..member.count()? {
                budget.charge(256)?;
                graph.record(member.text()?, member.text()?);
            }
        }
    }
    state.finish()?;
    if at_offset && !valid_offset {
        return Err(invalid());
    }
    let resolved = selected.filter(|_| !ambiguous);
    out.write(&[if ambiguous {
        2
    } else if matches!(kind, 1..=5) && resolved.is_none() {
        1
    } else {
        0
    }])?;
    out.optional(resolved)?;
    let users = if let Some(name) = resolved
        && matches!(kind, 3 | 4)
    {
        graph.search(name, kind == 4, || budget.charge(0))?
    } else {
        BTreeSet::new()
    };
    let mark = out.bytes.len();
    out.count(0)?;
    let mut hits = 0u32;
    let mut authority = None;
    if let Some(name) = resolved {
        for mut member in facts {
            for _ in 0..member.count()? {
                budget.charge(0)?;
                let start = member.0;
                let identity = member.text()?;
                member.bytes()?;
                member.take(8)?;
                let declaration = member.byte()? != 0;
                if match kind {
                    1 => declaration && identity == name,
                    2 => !declaration && identity == name,
                    3 | 4 => declaration && users.contains(identity),
                    _ => false,
                } {
                    budget.emit(1)?;
                    out.write(&start[..start.len() - member.0.len() - 1])?;
                    hits = hits.checked_add(1).ok_or(Refusal::Limit(Limit::Output))?;
                }
            }
            if kind == 5 {
                for _ in 0..member.count()? {
                    budget.charge(0)?;
                    member.bytes()?;
                    member.bytes()?;
                }
                for _ in 0..member.count()? {
                    budget.charge(0)?;
                    let identity = member.text()?;
                    let evidence = member.bytes()?;
                    if name == identity {
                        authority = Some(evidence);
                    }
                }
            }
        }
    }
    out.bytes[mark..mark + 4].copy_from_slice(&hits.to_le_bytes());
    out.write(&[u8::from(authority.is_some())])?;
    if let Some(row) = authority {
        budget.emit(1)?;
        out.write(row)?;
    }
    out.count(0)?;
    Ok(out.bytes)
}
