use std::fmt;
use std::io::Write;
use std::time::{Duration, Instant};

use super::session::{HostReply, Launch, Mode};

const ARGUMENT: &str = "--runner-slow-request-flight";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sample {
    pub(super) deadline_miss: bool,
    pub(super) worker_ns: Option<u64>,
    pub(super) store_reply_ns: Option<u64>,
    pub(super) total_ns: u64,
    pub(super) observed: u64,
    pub(super) suppressed: u64,
    pub(super) lost: u64,
}

#[derive(Debug)]
pub(super) struct Recorder {
    threshold_ms: u64,
    interval: Duration,
    last: Option<Instant>,
    observed: u64,
    suppressed: u64,
    lost: u64,
}

impl Recorder {
    pub(super) fn configure(recorder: Option<&Self>, launch: &mut Launch) {
        launch.args.retain(|word| {
            word != ARGUMENT
                && !word
                    .strip_prefix(ARGUMENT)
                    .is_some_and(|tail| tail.starts_with('='))
        });
        if let Some(recorder) = recorder
            && matches!(launch.mode, Mode::Serving(..))
            && launch.recording.is_none()
        {
            launch.args.push(format!(
                "{ARGUMENT}={},{}",
                recorder.threshold_ms,
                recorder.interval.as_millis()
            ));
        }
    }

    pub(super) fn offer(&mut self, sample: Sample) {
        self.record(sample, Instant::now, hirsel_guard::output::stderr());
    }

    fn record(&mut self, sample: Sample, now: impl Fn() -> Instant, mut stderr: impl Write) {
        self.observed = self.observed.saturating_add(sample.observed);
        self.lost = self.lost.saturating_add(sample.lost);
        self.suppressed = self.suppressed.saturating_add(sample.suppressed);
        if self
            .last
            .is_some_and(|last| now().duration_since(last) < self.interval)
        {
            self.suppressed = self.suppressed.saturating_add(1);
            return;
        }

        let terminal = if sample.deadline_miss {
            "deadline_miss"
        } else {
            "replied"
        };
        let worker = Stage(sample.worker_ns);
        let store_reply = Stage(sample.store_reply_ns);
        let total = sample.total_ns;
        let reply = Stage((!sample.deadline_miss).then_some(total));
        let (observed, suppressed, lost) = (self.observed, self.suppressed, self.lost);
        if writeln!(
            stderr,
            "runner request terminal={terminal} dispatch_ns=0 worker_ns={worker} store_reply_ns={store_reply} reply_ns={reply} total_ns={total} observed={observed} suppressed={suppressed} lost={lost}"
        ).is_ok() {
            self.observed = 0;
            self.suppressed = 0;
            self.lost = 0;
        } else {
            self.lost = self.lost.saturating_add(1);
        }
        self.last = Some(now());
    }
}

struct Stage(Option<u64>);

impl fmt::Display for Stage {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(ns) => fmt::Display::fmt(&ns, out),
            None => out.write_str("-"),
        }
    }
}

pub(super) fn end_reason_name(result: u8, number: u8) -> &'static str {
    match (result, number) {
        (0, 0) => "Stopped",
        (1, 0) => "Unstarted",
        (2, 0) => "Forced",
        (3, 0) => "Deposed",
        (4, 0) => "Start(Open)",
        (4, 1) => "Start(Listen)",
        (4, 2) => "Start(Missing)",
        (4, 3) => "Start(DuplicateSetting)",
        (4, 4) => "Start(InapplicableSetting)",
        (4, 5) => "Start(Exceeds)",
        (4, 6) => "Start(ServerReserve)",
        (4, 7) => "Start(Full)",
        (4, 8) => "Start(Route)",
        (4, 9) => "Start(StopLost)",
        (4, 10) => "Start(Seated)",
        (4, 11) => "Start(NoSeat)",
        _ => "Unknown",
    }
}

pub(super) fn consume_reply(
    recorder: &mut Option<Recorder>,
    end_reason: &mut Option<&'static str>,
    reply: HostReply,
) -> Option<HostReply> {
    match reply {
        HostReply::Flight(sample) => {
            if let Some(recorder) = recorder {
                recorder.offer(sample);
            }
            None
        }
        HostReply::Ended(result, number) => {
            end_reason.get_or_insert_with(|| end_reason_name(result, number));
            None
        }
        HostReply::Drained => {
            end_reason.get_or_insert("Stopped");
            Some(HostReply::Drained)
        }
        HostReply::Deposed(..) => {
            end_reason.get_or_insert("Deposed");
            Some(reply)
        }
        reply => Some(reply),
    }
}
