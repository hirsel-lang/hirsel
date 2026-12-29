mod corpus;

use goblin::archive::{Archive, Index, Member};
use goblin::mach::{MachO, symbols::*};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn word(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn blob(out: &mut Vec<u8>, b: &[u8]) {
    word(out, b.len() as u64);
    out.extend_from_slice(b);
}
fn guard(b: &[u8]) -> u64 {
    b.len() as u64 + b.last().copied().unwrap_or_default() as u64
}

fn object(raw: &[u8], check: bool, out: &mut Vec<u8>) -> Result<u64> {
    let m = MachO::parse(raw, 0)?;
    let h = &m.header;
    let mut sum = h.cputype as u64 + h.filetype as u64 + m.load_commands.len() as u64;
    if check {
        for v in [h.cputype, h.cpusubtype, h.filetype] {
            word(out, v as u64);
        }
        word(out, m.load_commands.len() as u64);
        for c in &m.load_commands {
            word(out, c.command.cmd() as u64);
            word(out, c.offset as u64);
            word(out, c.command.cmdsize() as u64);
        }
    }
    let mut count = 0u64;
    for seg in &m.segments {
        for section in seg {
            let (s, bytes) = section?;
            if bytes.len() as u64 != s.size {
                return Err("short section".into());
            }
            count += 1;
            sum += s.size + s.offset as u64 + s.nreloc as u64;
            if check {
                blob(out, s.name()?.as_bytes());
                blob(out, s.segname()?.as_bytes());
                for v in [
                    s.flags as u64,
                    s.addr,
                    s.size,
                    s.offset as u64,
                    s.align as u64,
                    s.reloff as u64,
                    s.nreloc as u64,
                ] {
                    word(out, v);
                }
                blob(out, bytes);
            }
        }
    }
    if check {
        word(out, count);
    }
    let mut definitions = Vec::new();
    let mut imports = Vec::new();
    let mut n = 0;
    for entry in m.symbols() {
        let (name, s) = entry?;
        n += 1;
        if !s.is_stab() {
            match s.get_type() {
                N_PBUD => imports.push(name),
                N_UNDF if s.is_global() && s.n_value == 0 => imports.push(name),
                N_SECT | N_ABS | N_INDR | N_UNDF if s.is_global() => definitions.push(name),
                _ => (),
            }
        }
        if check {
            blob(out, name.as_bytes());
            out.push(s.n_type);
            out.push(s.n_sect as u8);
            out.extend_from_slice(&s.n_desc.to_le_bytes());
            word(out, s.n_value);
        }
    }
    if check {
        word(out, n);
    }
    for names in [&definitions, &imports] {
        if check {
            word(out, names.len() as u64);
        }
        for name in names {
            sum += guard(name.as_bytes());
            if check {
                blob(out, name.as_bytes());
            }
        }
    }
    Ok(sum + n)
}

fn archive(raw: &[u8], check: bool, out: &mut Vec<u8>) -> Result<u64> {
    if !raw.starts_with(goblin::archive::MAGIC) {
        return Err("bad archive".into());
    }
    let mut pos = 8;
    let first = Member::parse(raw, &mut pos)?;
    if first.extended_name() != "__.SYMDEF SORTED" {
        return Err("missing index".into());
    }
    let data = raw.get(pos..pos + first.size()).ok_or("short index")?;
    let index = Index::parse_bsd_symdef(data)?;
    pos += first.size();
    let mut members = BTreeMap::new();
    let mut sum = 0;
    while pos < raw.len() {
        pos += pos % 2;
        let m = Member::parse(raw, &mut pos)?;
        let bytes = raw.get(pos..pos + m.size()).ok_or("short member")?;
        let name = m.extended_name();
        sum += guard(name.as_bytes()) + bytes.len() as u64;
        members.insert(m.header_offset as u32, name);
        pos += m.size();
        if check {
            blob(out, name.as_bytes());
            blob(out, bytes);
        }
    }
    if check {
        word(out, members.len() as u64);
        word(out, index.size as u64);
    }
    let mut prev = "";
    for (&sym, at) in index.strtab.iter().zip(&index.symbol_indexes) {
        let member = members.get(at).ok_or("unknown member")?;
        if sym < prev {
            return Err("unsorted index".into());
        }
        prev = sym;
        sum += guard(sym.as_bytes()) + guard(member.as_bytes());
        if check {
            blob(out, sym.as_bytes());
            blob(out, member.as_bytes());
        }
    }
    Ok(sum)
}

// Archive::parse resolves names itself but discards ranlib order.
fn cross_check(raw: &[u8], expected: &[u8]) -> Result<()> {
    let a = Archive::parse(raw)?;
    let mut out = Vec::new();
    let mut rows = Vec::new();
    for (name, _, symbols) in a.summarize() {
        blob(&mut out, name.as_bytes());
        blob(&mut out, a.extract(name, raw)?);
        rows.extend(symbols.into_iter().map(|sym| (sym, name)));
    }
    rows.sort();
    word(&mut out, a.len() as u64);
    word(&mut out, rows.len() as u64);
    for (sym, name) in rows {
        blob(&mut out, sym.as_bytes());
        blob(&mut out, name.as_bytes());
    }
    if out != expected {
        return Err("Goblin index disagreement".into());
    }
    Ok(())
}

fn sha256(bytes: &[u8]) -> Result<String> {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child.stdin.take().unwrap().write_all(bytes)?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err("sha256sum failed".into());
    }
    Ok(String::from_utf8(output.stdout)?[..64].to_owned())
}

fn count(op: &str) -> Result<usize> {
    match op {
        "object" => Ok(corpus::OBJECTS),
        "archive" => Ok(corpus::ARCHIVES),
        "reject" => Ok(corpus::NEGATIVES),
        _ => Err("expected object, archive or reject".into()),
    }
}

fn visit(op: &str, i: usize, raw: &[u8], check: bool, out: &mut Vec<u8>) -> Result<u64> {
    let result = if op == "object" || (op == "reject" && i < 64) {
        object(raw, check, out)
    } else {
        archive(raw, check, out)
    };
    if op != "reject" {
        return result;
    }
    match result {
        Err(_) => Ok(1),
        Ok(_) => Err(format!("accepted reject-{i}").into()),
    }
}

fn check(dir: &Path) -> Result<()> {
    for op in ["object", "archive", "reject"] {
        for i in 0..count(op)? {
            let name = format!("{op}-{i}");
            let raw = fs::read(dir.join(&name))?;
            let mut out = Vec::new();
            let sum = visit(op, i, &raw, op != "reject", &mut out)?;
            if op == "reject" {
                if (64..112).contains(&i) && Archive::parse(&raw).is_ok() {
                    return Err(format!("Archive accepted {name}").into());
                }
                println!("{name} rejected");
            } else {
                if op == "archive" {
                    cross_check(&raw, &out)?;
                }
                println!("{name} {} {sum}", sha256(&out)?);
            }
        }
    }
    Ok(())
}

fn toggle(path: Option<&Path>, cmd: &[u8]) -> Result<()> {
    if let Some(dir) = path {
        File::options()
            .write(true)
            .open(dir.join("perf.ctl"))?
            .write_all(cmd)?;
        let mut got = [0; 5];
        File::open(dir.join("perf.ack"))?.read_exact(&mut got)?;
        if got != *b"ack\n\0" {
            return Err("perf ack".into());
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let op = args.first().ok_or("missing row")?.as_str();
    let dir = Path::new(args.get(1).ok_or("missing directory")?).join("corpus");
    match op {
        "generate" => return Ok(corpus::generate(&dir)?),
        "check" => return check(&dir),
        _ => (),
    }
    let rounds: u64 = args.get(2).ok_or("missing rounds")?.parse()?;
    let fifo = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let inputs = (0..count(op)?)
        .map(|i| fs::read(dir.join(format!("{op}-{i}"))))
        .collect::<std::io::Result<Vec<_>>>()?;
    let units = rounds * inputs.len() as u64;
    let mut sum = 0;
    let mut out = Vec::new();
    toggle(fifo, b"enable\n")?;
    let start = Instant::now();
    for _ in 0..rounds {
        for (i, raw) in inputs.iter().enumerate() {
            sum += visit(op, i, std::hint::black_box(raw), false, &mut out)?;
        }
    }
    let ns = start.elapsed().as_nanos();
    toggle(fifo, b"disable\n")?;
    println!(r#"{{"op":"{op}","rounds":{rounds},"units":{units},"guard":{sum},"kernel_ns":{ns}}}"#);
    Ok(())
}
