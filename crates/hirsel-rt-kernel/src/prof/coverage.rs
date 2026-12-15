use super::*;

const CATEGORIES: [Kind; 4] = [Kind::Task, Kind::Mark, Kind::Alloc, Kind::CpuSample];

fn category(kind: Kind) -> usize {
    match kind {
        Kind::Mark | Kind::Link | Kind::UnitTime | Kind::UnitState | Kind::Counter => 1,
        kind if kind.is_memory() => 2,
        Kind::CpuSample | Kind::CodeFrames => 3,
        _ => 0,
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Gaps {
    windows: [[[u64; 3]; 4]; 2],
    pub(super) pending: bool,
}

impl Gaps {
    pub(super) fn add(&mut self, kind: Kind, cause: GapCause, now: u64) {
        let [count, first, last] = &mut self.windows[cause as usize - 1][category(kind)];
        *first = if *count == 0 { now } else { (*first).min(now) };
        *count += 1;
        *last = (*last).max(now);
        self.pending = true;
    }

    fn records(&self, sequence: u64) -> impl Iterator<Item = (usize, [u64; 6])> {
        [GapCause::Lost, GapCause::Omitted]
            .into_iter()
            .zip(&self.windows)
            .flat_map(move |(cause, windows)| {
                CATEGORIES.into_iter().zip(windows).enumerate().filter_map(
                    move |(index, (kind, &[count, first, last]))| {
                        (count != 0).then_some((
                            index,
                            [cause as u64, count, first, last, sequence, kind as u64],
                        ))
                    },
                )
            })
    }
}

thread_local! {
    static NESTED: Cell<Option<Gaps>> = const { Cell::new(None) };
}

#[cold]
pub(super) fn nested(kind: Kind) {
    if TASKS.get() || kind.is_untimed() {
        let mut gaps = NESTED.take().unwrap_or_default();
        gaps.add(kind, GapCause::Omitted, now_ns());
        NESTED.set(Some(gaps));
    }
}

impl Writer {
    pub(super) fn take_nested(&mut self) {
        if let Some(gaps) = NESTED.take() {
            for (i, (dst, [n, first, last])) in self.gaps.windows[1]
                .iter_mut()
                .zip(gaps.windows[1])
                .enumerate()
            {
                if n != 0 {
                    dst[1] = if dst[0] == 0 {
                        first
                    } else {
                        dst[1].min(first)
                    };
                    dst[0] += n;
                    dst[2] = dst[2].max(last);
                    self.lost += n;
                    if CATEGORIES[i].is_memory() {
                        self.memory_emitted += n;
                    }
                    self.gaps.pending = true;
                }
            }
        }
    }

    pub(super) fn flush_gaps(&mut self, now: u64) -> bool {
        if !self.gaps.pending {
            return true;
        }
        let gaps = self.gaps;
        for (category, words) in gaps.records(self.thread.sequence) {
            match self.write(now, Kind::Gap, &words, &[]) {
                Ok(()) => {
                    self.gaps.windows[words[0] as usize - 1][category] = [0; 3];
                }
                Err(GapCause::Lost) => return false,
                Err(GapCause::Omitted) => return true,
            }
        }
        self.gaps.pending = false;
        true
    }
}

fn write_words(output: &mut impl Write, tid: u32, kind: Kind, words: &[u64]) -> io::Result<()> {
    output.write_all(&header(now_ns(), tid, kind as u16, words.len() as u16, 0))?;
    for word in words {
        output.write_all(&word.to_le_bytes())?;
    }
    Ok(())
}

pub(super) fn loss_footer(output: &mut impl Write, worker: &Thread) -> io::Result<()> {
    if let Some(gaps) = worker.tail.get() {
        for (_, words) in gaps.records(worker.sequence) {
            write_words(output, worker.tid, Kind::Gap, &words)?;
        }
    }
    write_words(
        output,
        worker.tid,
        Kind::Loss,
        &[
            worker.lost.load(Ordering::Relaxed),
            worker.memory_emitted.load(Ordering::Relaxed),
            worker.sequence,
        ],
    )
}

pub(super) fn end(
    output: &mut impl Write,
    expected: u64,
    tasks: bool,
    memory: bool,
) -> io::Result<()> {
    write_words(
        output,
        0,
        Kind::End,
        &[expected, u64::from(tasks), u64::from(memory)],
    )
}
