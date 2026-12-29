use std::fs;
use std::io::{Cursor, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Instant;

use zip::result::{ZipError, ZipResult};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const SEED: u64 = 0x5a495036;
const SMALL: usize = 2048;
const MIXED: usize = 48;
const MIXED_BYTES: usize = 16 << 20;
const METADATA_ROUNDS: usize = 32;
const SMALL_ROUNDS: usize = 16;
const REJECT_ROUNDS: usize = 64;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[derive(PartialEq)]
struct Member {
    name: String,
    method: CompressionMethod,
    body: Vec<u8>,
}

fn code(method: CompressionMethod) -> u8 {
    match method {
        CompressionMethod::Stored => 0,
        CompressionMethod::Deflated => 8,
        CompressionMethod::Zstd => 93,
        other => panic!("unexpected method {other:?}"),
    }
}

fn records(size: usize, random: &mut Random) -> Vec<u8> {
    const WORDS: [&str; 16] = [
        "archive", "member", "offset", "release", "package", "module", "digest", "version",
        "header", "linux", "stable", "source", "binary", "target", "number", "record",
    ];
    let mut out = Vec::with_capacity(size + 256);
    while out.len() < size {
        write!(
            out,
            "{{\"id\":{},\"name\":\"{}-{}\",\"kind\":\"{}\",\"path\":\"{}/{}/{:04x}\",\"size\":{}}}\n",
            random.below(1 << 20),
            WORDS[random.below(16)],
            WORDS[random.below(16)],
            WORDS[random.below(16)],
            WORDS[random.below(16)],
            WORDS[random.below(16)],
            random.below(1 << 16),
            random.below(1 << 24),
        )
        .unwrap();
    }
    out.truncate(size);
    out
}

fn instructions(size: usize, random: &mut Random) -> Vec<u8> {
    let blocks: Vec<[u8; 12]> = (0..512)
        .map(|_| {
            let (a, b) = (random.next().to_le_bytes(), random.next().to_le_bytes());
            let mut block = [0; 12];
            block[..8].copy_from_slice(&a);
            block[8..].copy_from_slice(&b[..4]);
            block
        })
        .collect();
    let mut out = Vec::with_capacity(size + 16);
    while out.len() < size {
        let word = random.next();
        out.extend_from_slice(&blocks[(word & 511) as usize & (word >> 9) as usize & 511]);
        out.extend_from_slice(&[(word >> 32) as u8, (word >> 40) as u8 & 15, 0, 0]);
    }
    out.truncate(size);
    out
}

fn small() -> Vec<Member> {
    let mut random = Random(SEED);
    (0..SMALL)
        .map(|i| {
            let size = 32 + random.below(225);
            Member {
                name: if i % 8 == 0 {
                    format!("modules/{:02}/größe-{i:04}.txt", i / 64)
                } else {
                    format!("modules/{:02}/item-{i:04}.txt", i / 64)
                },
                method: CompressionMethod::Stored,
                body: records(size, &mut random),
            }
        })
        .collect()
}

fn mixed() -> Vec<Member> {
    let mut random = Random(SEED ^ 0xffff);
    let mut left = MIXED_BYTES;
    (0..MIXED)
        .map(|i| {
            let mean = left / (MIXED - i);
            let size = if i == MIXED - 1 { left } else { mean / 2 + random.below(mean) };
            left -= size;
            Member {
                name: format!("payload/{i:02}-Δ.{}", if i % 2 == 0 { "json" } else { "bin" }),
                method: [
                    CompressionMethod::Stored,
                    CompressionMethod::Deflated,
                    CompressionMethod::Zstd,
                ][i % 3],
                body: if i % 2 == 0 {
                    records(size, &mut random)
                } else {
                    instructions(size, &mut random)
                },
            }
        })
        .collect()
}

fn options(member: &Member, wide: bool) -> SimpleFileOptions {
    let level = match member.method {
        CompressionMethod::Deflated => Some(6),
        CompressionMethod::Zstd => Some(1),
        _ => None,
    };
    SimpleFileOptions::DEFAULT
        .compression_method(member.method)
        .compression_level(level)
        .large_file(wide)
}

fn pack(members: &[Member], wide: impl Fn(usize) -> bool) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (i, member) in members.iter().enumerate() {
        writer.start_file(&*member.name, options(member, wide(i))).unwrap();
        writer.write_all(&member.body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn pack_stream(members: &[Member], wide: impl Fn(usize) -> bool) -> Vec<u8> {
    let mut writer = ZipWriter::new_stream(Vec::new());
    for (i, member) in members.iter().enumerate() {
        writer.start_file(&*member.name, options(member, wide(i))).unwrap();
        writer.write_all(&member.body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn save(members: &[Member]) -> Vec<u8> {
    let mut out = (members.len() as u32).to_le_bytes().to_vec();
    for m in members {
        out.extend_from_slice(&(m.name.len() as u32).to_le_bytes());
        out.extend_from_slice(&(m.body.len() as u32).to_le_bytes());
        out.push(code(m.method));
        out.extend_from_slice(m.name.as_bytes());
        out.extend_from_slice(&m.body);
    }
    out
}

fn load(raw: &[u8]) -> Vec<Member> {
    let word = |at: usize| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 4;
    (0..word(0))
        .map(|_| {
            let (name, body) = (word(at), word(at + 4));
            let method = match raw[at + 8] {
                0 => CompressionMethod::Stored,
                8 => CompressionMethod::Deflated,
                93 => CompressionMethod::Zstd,
                other => panic!("unexpected method {other}"),
            };
            at += 9;
            let member = Member {
                name: String::from_utf8(raw[at..at + name].to_vec()).unwrap(),
                method,
                body: raw[at + name..at + name + body].to_vec(),
            };
            at += name + body;
            member
        })
        .collect()
}

enum Fault {
    Path,
    Zip(ZipError),
}

impl From<ZipError> for Fault {
    fn from(why: ZipError) -> Self {
        Fault::Zip(why)
    }
}

fn kind(fault: &Fault) -> &'static str {
    match fault {
        Fault::Path => "path",
        Fault::Zip(ZipError::Io(why))
            if why.kind() == ErrorKind::InvalidData && why.to_string() == "Invalid checksum" =>
        {
            "checksum"
        }
        Fault::Zip(ZipError::InvalidArchive(why)) if why.contains("overlapping entries") => "overlap",
        Fault::Zip(ZipError::Io(_) | ZipError::InvalidArchive(_)) => "invalid",
        Fault::Zip(other) => panic!("unexpected refusal {other:?}"),
    }
}

struct Listed {
    name: String,
    method: CompressionMethod,
    size: u64,
}

// The strict checks of the peer cover what our reader always checks:
// headers that agree, no overlap, no unlisted record and enclosed names.
fn open(raw: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, Fault> {
    let mut archive = ZipArchive::new(Cursor::new(raw))?;
    archive.validate_header_consistency()?;
    for i in 0..archive.len() {
        if archive.by_index_data(i)?.enclosed_name().is_none() {
            return Err(Fault::Path);
        }
    }
    Ok(archive)
}

fn list(raw: &[u8]) -> Result<Vec<Listed>, Fault> {
    let archive = open(raw)?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index_data(i)?;
        out.push(Listed {
            name: entry.name()?.into_owned(),
            method: entry.compression(),
            size: entry.size(),
        });
    }
    Ok(out)
}

fn take_member<R: Read>(file: &mut zip::read::ZipFile<'_, R>, out: &mut Vec<Member>) -> ZipResult<()> {
    out.push(Member {
        name: file.name()?.into_owned(),
        method: file.compression(),
        body: Vec::with_capacity(file.size() as usize),
    });
    file.read_to_end(&mut out.last_mut().unwrap().body)?;
    Ok(())
}

fn extract(raw: &[u8], out: &mut Vec<Member>) -> Result<(), Fault> {
    let mut archive = open(raw)?;
    out.reserve(archive.len());
    for i in 0..archive.len() {
        take_member(&mut archive.by_index(i)?, out)?;
    }
    Ok(())
}

fn stream(mut raw: &[u8]) -> Result<Vec<Member>, Fault> {
    let mut out = Vec::new();
    while let Some(mut file) = zip::read::read_zipfile_from_stream(&mut raw)? {
        if file.enclosed_name().is_none() {
            return Err(Fault::Path);
        }
        take_member(&mut file, &mut out)?;
    }
    Ok(out)
}

fn verdict(raw: &[u8]) -> String {
    let mut out = Vec::new();
    match extract(raw, &mut out) {
        Ok(()) => "accepted".to_owned(),
        Err(why) => {
            let place = out.last().map_or("archive", |m| &m.name);
            format!("{place} {}", kind(&why))
        }
    }
}

struct Places {
    local: Vec<usize>,
    data: Vec<usize>,
    central: Vec<usize>,
    directory: usize,
    end: usize,
}

fn places(raw: &[u8]) -> Places {
    let mut archive = ZipArchive::new(Cursor::new(raw)).unwrap();
    let mut out = Places {
        local: vec![],
        data: vec![],
        central: vec![],
        directory: archive.central_directory_start() as usize,
        end: raw.len() - 22,
    };
    for i in 0..archive.len() {
        let file = archive.by_index(i).unwrap();
        out.local.push(file.header_start() as usize);
        out.data.push(file.data_start().unwrap() as usize);
        out.central.push(file.central_header_start() as usize);
    }
    out
}

fn get(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(raw[at..at + 4].try_into().unwrap())
}

fn put(raw: &mut [u8], at: usize, value: u32) {
    raw[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_count(raw: &mut [u8], end: usize, count: u16) {
    raw[end + 8..end + 10].copy_from_slice(&count.to_le_bytes());
    raw[end + 10..end + 12].copy_from_slice(&count.to_le_bytes());
}

fn sample_members() -> Vec<Member> {
    let mut random = Random(SEED ^ 0xbad);
    [
        ("a.txt", CompressionMethod::Stored),
        ("b.txt", CompressionMethod::Deflated),
        ("c.txt", CompressionMethod::Zstd),
    ]
    .into_iter()
    .map(|(name, method)| Member { name: name.to_owned(), method, body: records(2000, &mut random) })
    .collect()
}

// Remove n bytes that end at `at` in member i and lower its packed size to match.
fn cut_data(raw: &[u8], p: &Places, i: usize, n: usize) -> Vec<u8> {
    let packed = get(raw, p.central[i] + 20);
    let at = p.data[i] + packed as usize;
    let mut out = raw.to_vec();
    put(&mut out, p.local[i] + 18, packed - n as u32);
    put(&mut out, p.central[i] + 20, packed - n as u32);
    for j in i + 1..p.central.len() {
        put(&mut out, p.central[j] + 42, (p.local[j] - n) as u32);
    }
    put(&mut out, p.end + 16, (p.directory - n) as u32);
    out.drain(at - n..at);
    out
}

fn damaged() -> Vec<(&'static str, Vec<u8>)> {
    let members = sample_members();
    let good = pack(&members, |_| false);
    let p = places(&good);
    let edit = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut raw = good.clone();
        change(&mut raw);
        raw
    };
    let mut out = vec![
        ("end-signature", edit(&|r| r[p.end] ^= 1)),
        ("half-archive", edit(&|r| r.truncate(r.len() / 2))),
        ("central-size", edit(&|r| {
            let size = get(r, p.central[1] + 24);
            put(r, p.central[1] + 24, size + 1);
        })),
        ("local-name", edit(&|r| r[p.local[1] + 30] = b'x')),
        ("unlisted-record", edit(&|r| {
            let length = p.central[2] - p.central[1];
            let size = get(r, p.end + 12);
            put(r, p.end + 12, size - length as u32);
            put_count(r, p.end, 2);
            r.drain(p.central[1]..p.central[2]);
        })),
        ("stored-crc", edit(&|r| r[p.data[0] + 700] ^= 1)),
        ("deflate-cut", cut_data(&good, &p, 1, 40)),
        ("zstd-cut", cut_data(&good, &p, 2, 40)),
    ];

    let inner = pack(&members[..1], |_| false);
    let q = places(&inner);
    let outer = Member {
        name: "outer.bin".to_owned(),
        method: CompressionMethod::Stored,
        body: inner[..q.directory].to_vec(),
    };
    let mut raw = pack(&[outer], |_| false);
    let o = places(&raw);
    let mut entry = inner[q.central[0]..q.end].to_vec();
    put(&mut entry, 42, o.data[0] as u32);
    let size = get(&raw, o.end + 12);
    put(&mut raw, o.end + 12, size + entry.len() as u32);
    put_count(&mut raw, o.end, 2);
    raw.splice(o.end..o.end, entry);
    out.push(("overlap", raw));

    let mut escape = sample_members();
    escape[1].name = "../escape.txt".to_owned();
    out.push(("parent-path", pack(&escape, |_| false)));
    out
}

// The peer accepts these. APPNOTE decides, and the README gives the reason.
fn stricter() -> Vec<(&'static str, Vec<u8>)> {
    let mut raw = pack_stream(&sample_members()[..1], |_| false);
    let p = places(&raw);
    let packed = get(&raw, p.central[0] + 20) as usize;
    raw[p.data[0] + packed + 4] ^= 1;
    let mut back = sample_members();
    back[1].name = "folder\\b.txt".to_owned();
    vec![("descriptor-crc", raw), ("backslash-path", pack(&back, |_| false))]
}

fn write_file(name: &str, raw: &[u8]) {
    fs::write(name, raw).unwrap();
}

fn read_file(name: &str) -> Vec<u8> {
    fs::read(name).unwrap_or_else(|why| panic!("{name}: {why}"))
}

fn some_wide(i: usize) -> bool {
    i % 4 == 1
}

fn generate() {
    let (small, mixed) = (small(), mixed());
    write_file("small.members", &save(&small));
    write_file("mixed.members", &save(&mixed));
    write_file("small.zip", &pack(&small, |_| false));
    write_file("sized.zip", &pack(&mixed, some_wide));
    write_file("mixed.zip", &pack_stream(&mixed, some_wide));
    for (name, raw) in damaged() {
        write_file(&format!("bad-{name}.zip"), &raw);
    }
    for (name, raw) in stricter() {
        write_file(&format!("strict-{name}.zip"), &raw);
    }
}

fn print_list(archive: &str, listed: &[Listed]) {
    println!("{archive} {}", listed.len());
    for entry in listed {
        println!("{} {} {}", entry.name, code(entry.method), entry.size);
    }
}

fn same(got: &[Member], want: &[Member]) -> bool {
    got == want
}

fn ok<T>(result: Result<T, Fault>) -> T {
    result.unwrap_or_else(|why| panic!("refused as {}", kind(&why)))
}

fn check() {
    let (small, mixed) = (small(), mixed());
    for (name, want) in [("small.zip", &small), ("mixed.zip", &mixed), ("sized.zip", &mixed)] {
        let raw = read_file(name);
        print_list(name, &ok(list(&raw)));
        let mut got = vec![];
        ok(extract(&raw, &mut got));
        assert!(same(&got, want), "{name}");
    }
    assert!(same(&ok(stream(&read_file("sized.zip"))), &mixed), "stream");
    for (prefix, cases) in [("bad", damaged()), ("strict", stricter())] {
        for (name, _) in cases {
            println!("{prefix}-{name}.zip {}", verdict(&read_file(&format!("{prefix}-{name}.zip"))));
        }
    }
}

// Archives that Hirsel wrote.
fn check_written() {
    for (name, want) in [("small", small()), ("mixed", mixed()), ("wide", mixed())] {
        let mut got = vec![];
        ok(extract(&read_file(&format!("hirsel-{name}.zip")), &mut got));
        assert!(same(&got, &want), "hirsel-{name}.zip");
    }
}

fn toggle(fifo: Option<(&str, &str)>, command: &str) {
    let Some((ctl, ack)) = fifo else { return };
    if !Path::new(ctl).exists() {
        return;
    }
    fs::OpenOptions::new().write(true).open(ctl).unwrap().write_all(command.as_bytes()).unwrap();
    let mut got = [0; 5];
    fs::File::open(ack).unwrap().read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn timed<T>(fifo: Option<(&str, &str)>, work: impl FnOnce() -> T) -> (T, u128) {
    toggle(fifo, "enable\n");
    let start = Instant::now();
    let out = work();
    let elapsed = start.elapsed().as_nanos();
    toggle(fifo, "disable\n");
    (out, elapsed)
}

fn run(row: &str, fifo: Option<(&str, &str)>) {
    let small_row = matches!(row, "metadata" | "extract-small" | "write-small");
    let want = if small_row {
        load(&read_file("small.members"))
    } else if row == "reject" {
        vec![]
    } else {
        load(&read_file("mixed.members"))
    };
    let plain: usize = want.iter().map(|m| m.body.len()).sum();
    let (archives, bytes, ns) = match row {
        "metadata" => {
            let inputs = vec![read_file("small.zip"); METADATA_ROUNDS];
            let (got, ns) = timed(fifo, || inputs.iter().map(|raw| ok(list(raw))).collect::<Vec<_>>());
            for listed in &got {
                assert!(listed.len() == want.len());
                assert!(listed.iter().zip(&want).all(|(a, b)| a.name == b.name
                    && a.method == b.method
                    && a.size == b.body.len() as u64));
            }
            (METADATA_ROUNDS, 0, ns)
        }
        "extract-small" | "extract-mixed" => {
            let rounds = if small_row { SMALL_ROUNDS } else { 1 };
            let raw = read_file(if small_row { "small.zip" } else { "mixed.zip" });
            let (got, ns) = timed(fifo, || {
                (0..rounds)
                    .map(|_| {
                        let mut out = vec![];
                        ok(extract(&raw, &mut out));
                        out
                    })
                    .collect::<Vec<_>>()
            });
            assert!(got.iter().all(|members| same(members, &want)));
            (rounds, rounds * plain, ns)
        }
        "stream-mixed" => {
            let raw = read_file("sized.zip");
            let (got, ns) = timed(fifo, || ok(stream(&raw)));
            assert!(same(&got, &want));
            (1, plain, ns)
        }
        "write-small" | "write-mixed" => {
            let rounds = if small_row { SMALL_ROUNDS } else { 1 };
            let (got, ns) =
                timed(fifo, || (0..rounds).map(|_| pack(&want, |_| false)).collect::<Vec<_>>());
            for raw in &got {
                let mut back = vec![];
                ok(extract(raw, &mut back));
                assert!(same(&back, &want));
            }
            (rounds, rounds * plain, ns)
        }
        "reject" => {
            let cases: Vec<_> = damaged().into_iter().map(|(name, _)| read_file(&format!("bad-{name}.zip"))).collect();
            let (refused, ns) = timed(fifo, || {
                let mut refused = 0;
                for _ in 0..REJECT_ROUNDS {
                    for raw in &cases {
                        refused += usize::from(extract(raw, &mut vec![]).is_err());
                    }
                }
                refused
            });
            assert_eq!(refused, REJECT_ROUNDS * cases.len());
            (refused, 0, ns)
        }
        _ => panic!("unknown row"),
    };
    let members = archives * want.len();
    println!(
        "{{\"kernel_ns\":{ns},\"archives\":{archives},\"members\":{members},\"bytes\":{bytes},\"verified\":true}}"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["generate"] => generate(),
        ["check"] => check(),
        ["check-written"] => check_written(),
        ["run", row, dir] => {
            std::env::set_current_dir(dir).unwrap();
            run(row, None);
        }
        ["run", row, dir, "--perf-fifo", ctl, ack] => {
            std::env::set_current_dir(dir).unwrap();
            run(row, Some((ctl, ack)));
        }
        _ => panic!("usage: peer generate | check | check-written | run ROW DIR [--perf-fifo CTL ACK]"),
    }
}
