use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Instant;
use tar::{Archive, Builder, Entry, EntryType, Header};

const INPUTS: [&str; 3] = ["stream.tar", "small.tar", "pax.tar"];
const COUNTS: [usize; 3] = [256, 12032, 4096];

#[link(name = "crypto")]
extern "C" {
    fn SHA256(input: *const u8, len: usize, digest: *mut u8) -> *mut u8;
}

fn digest(bytes: &[u8]) -> String {
    let mut hash = [0; 32];
    // Both slices live across the one-shot OpenSSL call, with all 32 output bytes writable.
    assert!(!unsafe { SHA256(bytes.as_ptr(), bytes.len(), hash.as_mut_ptr()) }.is_null());
    let mut text = String::with_capacity(64);
    for byte in hash {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut data = vec![0; n];
        for chunk in data.chunks_mut(8) {
            chunk.copy_from_slice(&self.next().to_le_bytes()[..chunk.len()]);
        }
        data
    }
}

struct Member {
    path: String,
    link: String,
    kind: EntryType,
    mode: u32,
    seconds: u64,
    nanos: u32,
    body: Vec<u8>,
}

fn member(rng: &mut SplitMix64, group: usize, i: usize) -> Member {
    let prefix = format!("{group}/{i:05}");
    let pax = group == 2 || (group == 0 && i % 8 == 1);
    let kind = if group != 0 && i % 16 == 2 {
        EntryType::Symlink
    } else if group == 1 && i % 32 == 3 {
        EntryType::Directory
    } else {
        EntryType::Regular
    };
    let path = if pax {
        format!("{prefix}/{}file-λ", "sources/日本語/".repeat(17))
    } else if kind.is_dir() {
        format!("{prefix}/src/")
    } else if group == 1 && i % 32 == 4 {
        format!("{prefix}/{}mod.rs", "component/".repeat(12))
    } else {
        format!("{prefix}/src/unit-{:08x}", rng.next() as u32)
    };
    let link = if !kind.is_symlink() {
        String::new()
    } else if pax {
        format!("{}target-{i}", "référence/".repeat(13))
    } else {
        format!("src/target-{i}")
    };
    let size = if !kind.is_file() {
        0
    } else if group == 0 {
        32768 + rng.next() as usize % (224 * 1024 + 1)
    } else if group == 2 {
        rng.next() as usize % 513
    } else {
        match i % 16 {
            0 => 0,
            1 => 4096,
            5 => rng.next() as usize % 4097,
            _ => rng.next() as usize % 1025,
        }
    };
    Member {
        path,
        link,
        kind,
        mode: if kind.is_dir() || i % 7 == 0 {
            0o755
        } else {
            0o644
        },
        seconds: 1_700_000_000 + rng.next() % 1_000_000,
        nanos: if pax {
            (rng.next() % 999_999_999 + 1) as u32
        } else {
            0
        },
        body: rng.bytes(size),
    }
}

fn header(kind: EntryType, size: usize, mode: u32, seconds: u64) -> Header {
    let mut h = Header::new_ustar();
    h.set_entry_type(kind);
    h.set_mode(mode);
    h.set_uid(0);
    h.set_gid(0);
    h.set_mtime(seconds);
    h.set_size(size as u64);
    h
}

fn write(members: &[Member], out: &mut Vec<u8>) -> io::Result<()> {
    let mut tar = Builder::new(out);
    for m in members {
        let mut h = header(m.kind, m.body.len(), m.mode, m.seconds);
        let mut path = m.path.as_str();
        if m.nanos != 0 {
            let time = format!("{}.{:09}", m.seconds, m.nanos);
            let size = m.body.len().to_string();
            let fields = [
                ("mtime", time.as_bytes()),
                ("size", size.as_bytes()),
                ("path", m.path.as_bytes()),
                ("linkpath", m.link.as_bytes()),
            ];
            let end = if m.link.is_empty() { 3 } else { 4 };
            tar.append_pax_extensions(fields[..end].iter().copied())?;
            path = "Member";
            h.set_mtime(0);
        } else if !m.link.is_empty() {
            h.set_link_name(&m.link)?;
        }
        tar.append_data(&mut h, path, &m.body[..])?;
    }
    tar.finish()
}

fn fixture(path: &str, body: &[u8], kind: EntryType, fields: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = Builder::new(Vec::new());
    tar.append_pax_extensions(fields.iter().copied()).unwrap();
    let mut h = header(kind, body.len(), 0o644, 17);
    if kind.is_hard_link() {
        h.set_link_name("other").unwrap();
    }
    tar.append_data(&mut h, path, body).unwrap();
    tar.into_inner().unwrap()
}

fn recheck(data: &mut [u8]) {
    let mut header = Header::new_ustar();
    header.as_mut_bytes().copy_from_slice(&data[..512]);
    header.set_cksum();
    data[..512].copy_from_slice(header.as_bytes());
}

fn cases() -> Vec<(String, Vec<u8>)> {
    let mut cases = Vec::new();
    for i in 0..8 {
        let base = fixture(&format!("src/unit-{i}"), b"abc", EntryType::Regular, &[]);
        let extended = fixture(
            "short",
            b"abc",
            EntryType::Regular,
            &[("path", b"src/long-name")],
        );
        let mut add = |name: &str, data: Vec<u8>| cases.push((format!("{name}-{i}"), data));
        let mut bad = base.clone();
        bad[i] ^= 1;
        add("checksum", bad);
        for (field, at) in [("mode", 100), ("size", 124), ("mtime", 136)] {
            let mut bad = base.clone();
            bad[at + i] = b'9';
            recheck(&mut bad);
            add(field, bad);
        }
        add("header-cut", base[..1 + i * 72].to_vec());
        add("next-cut", base[..1025 + i * 72].to_vec());
        add("padding-cut", base[..515 + i * 64].to_vec());
        add("end-cut", base[..1024 + i * 128].to_vec());
        let mut bad = extended.clone();
        bad[512..514].copy_from_slice(format!("{:02}", 30 + i).as_bytes());
        add("pax-length", bad);
        let mut bad = extended.clone();
        bad[514] = b'a' + i as u8;
        add("pax-space", bad);
        let mut bad = base.clone();
        bad[..3].copy_from_slice(b"../");
        bad[3] = b'a' + i as u8;
        recheck(&mut bad);
        add("parent", bad);
        add(
            "pax-parent",
            fixture(
                "short",
                b"abc",
                EntryType::Regular,
                &[("path", format!("src/../{i}").as_bytes())],
            ),
        );
        let mut bad = base.clone();
        bad[515 + i * 64] = 1;
        add("padding", bad);
        let mut bad = base.clone();
        bad[1536 + i * 64] = 1;
        add("second-zero", bad);
        let mut bad = base.clone();
        bad.extend_from_slice(&[0; 512]);
        bad[2048 + i * 64] = 1;
        add("trailer", bad);
        let mut bad = fixture("a", &[1; 16], EntryType::Regular, &[]);
        bad.truncate(512 + i);
        add("body-cut", bad);
    }
    assert_eq!(cases.len(), 128);
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    let mut gnu = Builder::new(Vec::new());
    let mut h = Header::new_gnu();
    h.set_mode(0o644);
    h.set_mtime(17);
    h.set_size(3);
    gnu.append_data(&mut h, "long/".repeat(26) + "file", &b"abc"[..])
        .unwrap();
    cases.push(("gnu-long".into(), gnu.into_inner().unwrap()));
    cases.push(("hard-link".into(), fixture("a", b"", EntryType::Link, &[])));
    let mut binary = fixture("a", b"abc", EntryType::Regular, &[]);
    binary[124..136].fill(0);
    binary[124] = 0x80;
    binary[135] = 3;
    recheck(&mut binary);
    cases.push(("base-256".into(), binary));
    for field in ["GNU.sparse.size", "SCHILY.realsize"] {
        cases.push((
            field.into(),
            fixture("a", b"abc", EntryType::Regular, &[(field, b"3")]),
        ));
    }
    cases
}

fn generate() {
    let mut rng = SplitMix64(0x54415231);
    for (group, path) in INPUTS.iter().enumerate() {
        let members: Vec<_> = (0..COUNTS[group])
            .map(|i| member(&mut rng, group, i))
            .collect();
        let mut data = Vec::new();
        write(&members, &mut data).unwrap();
        fs::write(path, data).unwrap();
    }
    let mut frames = Vec::new();
    for (name, data) in cases() {
        frames.extend_from_slice(&(name.len() as u32).to_le_bytes());
        frames.extend_from_slice(&(data.len() as u32).to_le_bytes());
        frames.extend_from_slice(name.as_bytes());
        frames.extend(data);
    }
    fs::write("cases.bin", frames).unwrap();
}

fn verdict(raw: &[u8]) -> Result<usize, &'static str> {
    let mut tar = Archive::new(raw);
    let mut count = 0;
    for entry in tar.entries().map_err(|_| "entries")? {
        let mut e = entry.map_err(|_| "entry")?;
        e.header().mode().map_err(|_| "mode")?;
        e.header().mtime().map_err(|_| "mtime")?;
        if let Some(fields) = e.pax_extensions().map_err(|_| "pax")? {
            for field in fields {
                field.map_err(|_| "pax")?;
            }
        }
        let mut body = Vec::new();
        e.read_to_end(&mut body).map_err(|_| "body")?;
        count += 1;
    }
    Ok(count)
}

fn verdicts(frames: &[u8]) -> String {
    let mut at = 0;
    let mut out = String::new();
    while at < frames.len() {
        let n = u32::from_le_bytes(frames[at..at + 4].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(frames[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8;
        let name = std::str::from_utf8(&frames[at..at + n]).unwrap();
        at += n;
        let data = &frames[at..at + size];
        if name == "gnu-long" {
            assert_eq!(read(data)[0].path, "long/".repeat(26) + "file");
        } else if name == "hard-link" {
            let entries = read(data);
            assert!(entries[0].kind.is_hard_link());
            assert_eq!(entries[0].link, "other");
        } else if name == "base-256" {
            assert_eq!(read(data)[0].body, b"abc");
        }
        match verdict(data) {
            Ok(count) => writeln!(out, "{name}\tlisted-{count}").unwrap(),
            Err(stage) => writeln!(out, "{name}\trefused-{stage}").unwrap(),
        }
        at += size;
    }
    out
}

// tar-rs exposes the PAX override as raw text. Only the valid corpus uses this conversion.
fn time(e: &mut Entry<'_, &[u8]>) -> (u64, u32) {
    if let Some(fields) = e.pax_extensions().unwrap() {
        for field in fields {
            let field = field.unwrap();
            if field.key_bytes() == b"mtime" {
                let (s, f) = field.value().unwrap().split_once('.').unwrap();
                return (
                    s.parse().unwrap(),
                    f.parse::<u32>().unwrap() * 10u32.pow(9 - f.len() as u32),
                );
            }
        }
    }
    (e.header().mtime().unwrap(), 0)
}

fn read(raw: &[u8]) -> Vec<Member> {
    let mut tar = Archive::new(raw);
    tar.entries()
        .unwrap()
        .map(|e| {
            let mut e = e.unwrap();
            let (seconds, nanos) = time(&mut e);
            let mut body = Vec::with_capacity(e.size() as usize);
            e.read_to_end(&mut body).unwrap();
            assert_eq!(body.len() as u64, e.size());
            Member {
                path: String::from_utf8(e.path_bytes().into_owned()).unwrap(),
                link: String::from_utf8(e.link_name_bytes().unwrap_or_default().into_owned())
                    .unwrap(),
                kind: e.header().entry_type(),
                mode: e.header().mode().unwrap(),
                seconds,
                nanos,
                body,
            }
        })
        .collect()
}

fn table(dir: &Path) -> Vec<Member> {
    INPUTS
        .iter()
        .flat_map(|path| read(&fs::read(dir.join(path)).unwrap()))
        .collect()
}

fn manifest(members: &[Member]) -> String {
    let mut text = String::new();
    for m in members {
        writeln!(
            text,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            m.path,
            m.link,
            m.kind.as_byte(),
            m.body.len(),
            m.mode,
            m.seconds,
            m.nanos,
            digest(&m.body)
        )
        .unwrap();
    }
    text
}

fn check() {
    let members = table(Path::new("."));
    let mut rng = SplitMix64(0x54415231);
    let mut index = 0;
    for (group, count) in COUNTS.into_iter().enumerate() {
        for i in 0..count {
            let expected = member(&mut rng, group, i);
            let got = &members[index];
            assert_eq!(got.path, expected.path);
            assert_eq!(got.link, expected.link);
            assert_eq!(got.kind, expected.kind);
            assert_eq!(
                (got.mode, got.seconds, got.nanos),
                (expected.mode, expected.seconds, expected.nanos)
            );
            assert!(got.body == expected.body);
            index += 1;
        }
    }
    assert_eq!(index, members.len());
    fs::write("peer.manifest", manifest(&members)).unwrap();
    fs::write("peer.verdicts", verdicts(&fs::read("cases.bin").unwrap())).unwrap();
    let mut out = Vec::with_capacity(80 << 20);
    write(&members, &mut out).unwrap();
    fs::write("peer.tar", &out).unwrap();
    fs::write("written.manifest", manifest(&read(&out))).unwrap();
}

fn scan(raw: &[u8], copy: bool, out: &mut Vec<u8>) -> (usize, u64) {
    let mut tar = Archive::new(raw);
    let mut count = 0;
    let mut sum = 0;
    for entry in tar.entries().unwrap() {
        let mut e = entry.unwrap();
        let (seconds, nanos) = time(&mut e);
        let path = e.path_bytes();
        let link = e.link_name_bytes().unwrap_or_default();
        sum += (path.len() + link.len()) as u64
            + path[0] as u64
            + e.size()
            + e.header().mode().unwrap() as u64
            + e.header().entry_type().as_byte() as u64
            + seconds
            + nanos as u64;
        if copy {
            io::copy(&mut e, out).unwrap();
        }
        count += 1;
    }
    (count, sum)
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    let Some(dir) = dir else { return };
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap();
    ctl.write_all(command).unwrap();
    drop(ctl);
    let mut got = [0u8; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut got)
        .unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn timed(dir: Option<&Path>, work: impl FnOnce()) -> u128 {
    perf_ctl(dir, b"enable\n");
    let begin = Instant::now();
    work();
    let ns = begin.elapsed().as_nanos();
    perf_ctl(dir, b"disable\n");
    ns
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let dir = args
        .get(3)
        .map(Path::new)
        .filter(|at| at.join("perf.ctl").exists());
    let op = args[2].as_str();
    let input = |name| fs::read(Path::new(&args[1]).join(name)).unwrap();
    if matches!(op, "generate" | "check" | "read-back") {
        std::env::set_current_dir(&args[1]).unwrap();
        return match op {
            "generate" => generate(),
            "check" => check(),
            _ => fs::write(
                "cross.manifest",
                manifest(&read(&fs::read("hirsel.tar").unwrap())),
            )
            .unwrap(),
        };
    }
    let (units, answer, ns) = if op == "write" {
        let members = table(Path::new(&args[1]));
        let mut out = vec![1u8; 80 << 20];
        std::hint::black_box(&mut out);
        out.clear();
        let ns = timed(dir, || write(&members, &mut out).unwrap());
        (members.len(), digest(manifest(&read(&out)).as_bytes()), ns)
    } else {
        let name = match op {
            "stream" => INPUTS[0],
            "metadata" => INPUTS[1],
            "pax" => INPUTS[2],
            _ => panic!("unknown row"),
        };
        let raw = input(name);
        let mut out = vec![1u8; if op == "stream" { raw.len() } else { 0 }];
        std::hint::black_box(&mut out);
        out.clear();
        let mut totals = (0, 0);
        let ns = timed(dir, || totals = scan(&raw, op == "stream", &mut out));
        let answer = digest(format!("{}:{}", totals.1, digest(&out)).as_bytes());
        (totals.0, answer, ns)
    };
    println!(r#"{{"op":"{op}","units":{units},"digest":"{answer}","kernel_ns":{ns}}}"#);
}
