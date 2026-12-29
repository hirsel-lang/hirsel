use jiff::{
    civil::DateTime,
    tz::{AmbiguousOffset, TimeZone},
    Timestamp,
};
use std::{env, fs, hint::black_box, io::Read, path::Path, time::Instant};

#[link(name = "crypto")]
extern "C" {
    fn SHA256(input: *const u8, len: usize, output: *mut u8) -> *mut u8;
}

fn digest(bytes: &[u8]) -> String {
    let mut hash = [0u8; 32];
    assert!(!unsafe { SHA256(bytes.as_ptr(), bytes.len(), hash.as_mut_ptr()) }.is_null());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

const ZONES: usize = 64;
const QUERIES: usize = 262144;

fn word<const N: usize>(data: &mut &[u8]) -> [u8; N] {
    let (a, b) = data.split_at(N);
    *data = b;
    a.try_into().unwrap()
}

fn zones(mut raw: &[u8]) -> Vec<(&str, &[u8])> {
    let mut result = Vec::new();
    for i in 0..ZONES + 3 {
        let n = if i < ZONES {
            u16::from_le_bytes(word(&mut raw)) as usize
        } else {
            0
        };
        let m = u32::from_le_bytes(word(&mut raw)) as usize;
        let name = if i < ZONES {
            std::str::from_utf8(&raw[..n]).unwrap()
        } else {
            "bad"
        };
        result.push((name, &raw[n..n + m]));
        raw = &raw[n + m..];
    }
    assert!(raw.is_empty());
    result
}

struct Query {
    zone: usize,
    utc: Timestamp,
    civil: DateTime,
}

fn queries(mut raw: &[u8]) -> Vec<Query> {
    assert_eq!(raw.len(), QUERIES * 24);
    let mut result = Vec::with_capacity(QUERIES);
    for _ in 0..QUERIES {
        let zone = u32::from_le_bytes(word(&mut raw)) as usize;
        let utc = i64::from_le_bytes(word(&mut raw));
        let wall = i64::from_le_bytes(word(&mut raw));
        let nanos = i32::from_le_bytes(word(&mut raw));
        result.push(Query {
            zone,
            utc: Timestamp::new(utc, nanos).unwrap(),
            civil: TimeZone::UTC.to_datetime(Timestamp::new(wall, nanos).unwrap()),
        });
    }
    result
}

enum Resolution {
    Unique(Timestamp),
    Ambiguous(Timestamp, Timestamp),
    Gap,
}

fn resolve(tz: &TimeZone, civil: DateTime) -> Resolution {
    match tz.to_ambiguous_timestamp(civil).offset() {
        AmbiguousOffset::Unambiguous { offset } => {
            Resolution::Unique(offset.to_timestamp(civil).unwrap())
        }
        AmbiguousOffset::Fold { before, after } => {
            let early = before.to_timestamp(civil).unwrap();
            let late = after.to_timestamp(civil).unwrap();
            assert!(early < late);
            Resolution::Ambiguous(early, late)
        }
        AmbiguousOffset::Gap { .. } => Resolution::Gap,
    }
}

fn put_timestamp(data: &mut Vec<u8>, t: Timestamp) {
    let frac = t.subsec_nanosecond();
    data.extend((t.as_second() - i64::from(frac < 0)).to_le_bytes());
    data.extend(frac.rem_euclid(1_000_000_000).to_le_bytes());
}

struct Answers {
    status: Vec<u8>,
    offsets: Vec<i32>,
    locals: Vec<DateTime>,
    resolutions: Vec<Resolution>,
}

impl Answers {
    fn batch(&mut self, mode: &str, blobs: &[(&str, &[u8])], tz: &[TimeZone], queries: &[Query]) {
        match mode {
            "parse" => {
                self.status.clear();
                for (i, &(name, raw)) in blobs.iter().enumerate() {
                    let ok = TimeZone::tzif(name, raw).is_ok();
                    assert_eq!(ok, i < ZONES);
                    self.status.push(u8::from(ok));
                }
            }
            "offset_at" => {
                self.offsets.clear();
                for q in queries {
                    self.offsets.push(tz[q.zone].to_offset(q.utc).seconds());
                }
            }
            "to_local" => {
                self.locals.clear();
                for q in queries {
                    self.locals.push(tz[q.zone].to_datetime(q.utc));
                }
            }
            "from_local" => {
                self.resolutions.clear();
                for q in queries {
                    self.resolutions.push(resolve(&tz[q.zone], q.civil));
                }
            }
            _ => panic!("unknown mode {mode}"),
        }
        black_box(self);
    }

    fn digest(&self) -> String {
        let mut data = self.status.clone();
        for offset in &self.offsets {
            data.extend(offset.to_le_bytes());
        }
        for c in &self.locals {
            data.extend(c.year().to_le_bytes());
            data.extend([
                c.month() as u8,
                c.day() as u8,
                c.hour() as u8,
                c.minute() as u8,
                c.second() as u8,
            ]);
            data.extend(c.subsec_nanosecond().to_le_bytes());
        }
        for r in &self.resolutions {
            match *r {
                Resolution::Unique(t) => {
                    data.push(1);
                    put_timestamp(&mut data, t);
                }
                Resolution::Ambiguous(early, late) => {
                    data.push(2);
                    put_timestamp(&mut data, early);
                    put_timestamp(&mut data, late);
                }
                Resolution::Gap => data.push(3),
            }
        }
        digest(&data)
    }
}

fn control(dir: Option<&String>, command: &str) {
    if let Some(dir) = dir {
        let ctl = Path::new(dir).join("perf.ctl");
        if !ctl.exists() {
            return;
        }
        fs::write(ctl, command).unwrap();
        let mut ack = [0u8; 5];
        fs::File::open(Path::new(dir).join("perf.ack"))
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let mode = &args[1];
    let rounds: usize = args[2].parse().unwrap();
    assert!(rounds > 0);
    let dir = Path::new(&args[3]);
    let raw = fs::read(dir.join("zones.bin")).unwrap();
    let blobs = zones(&raw);
    let (tz, qs) = if mode == "parse" {
        (vec![], vec![])
    } else {
        let tz = blobs[..ZONES]
            .iter()
            .map(|&(n, b)| TimeZone::tzif(n, b).unwrap())
            .collect::<Vec<_>>();
        (tz, queries(&fs::read(dir.join("queries.bin")).unwrap()))
    };
    let mut answers = Answers {
        status: Vec::with_capacity(blobs.len()),
        offsets: Vec::with_capacity(qs.len()),
        locals: Vec::with_capacity(qs.len()),
        resolutions: Vec::with_capacity(qs.len()),
    };
    answers.batch(mode, &blobs, &tz, &qs);
    control(args.get(4), "enable\n");
    let start = Instant::now();
    for _ in 0..rounds {
        answers.batch(mode, &blobs, &tz, &qs);
    }
    let ns = start.elapsed().as_nanos();
    control(args.get(4), "disable\n");
    let n = rounds
        * if mode == "parse" {
            blobs.len()
        } else {
            qs.len()
        };
    let digest = answers.digest();
    println!(r#"{{"mode":"{mode}","operations":{n},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
