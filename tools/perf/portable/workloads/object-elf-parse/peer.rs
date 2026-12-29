mod corpus;

use object::read::elf::{ElfFile64, FileHeader, ProgramHeader, Rela, SectionHeader, Sym};
use object::{elf, Endianness, Object};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Header,
    Sections,
    Symbols,
    Full,
}

const MODES: [(&str, Mode); 4] = [
    ("header", Mode::Header),
    ("sections", Mode::Sections),
    ("symbols", Mode::Symbols),
    ("full", Mode::Full),
];

#[derive(Default)]
struct Answer {
    guard: u64,
    bytes: Option<Vec<u8>>,
}

impl Answer {
    fn record<const N: usize>(&mut self, words: [u64; N]) {
        self.guard = self
            .guard
            .wrapping_add(words.iter().fold(0, |acc, x| acc ^ x));
        if let Some(buf) = &mut self.bytes {
            for word in words {
                buf.extend_from_slice(&word.to_le_bytes());
            }
        }
    }

    fn blob(&mut self, bytes: &[u8]) {
        self.record([bytes.len() as u64]);
        if let Some(&first) = bytes.first() {
            self.guard = self.guard.wrapping_add(first as u64);
        }
        if let Some(buf) = &mut self.bytes {
            buf.extend_from_slice(bytes);
        }
    }

    fn header(&mut self, h: &elf::FileHeader64<Endianness>, e: Endianness) {
        self.record([
            h.e_ident().os_abi.0 as u64,
            h.e_ident().abi_version as u64,
            h.e_type(e).0 as u64,
            h.e_machine(e).0 as u64,
            h.e_entry(e),
            h.e_phoff(e),
            h.e_shoff(e),
            h.e_flags(e).0 as u64,
            h.e_ehsize(e) as u64,
            h.e_phentsize(e) as u64,
            h.e_phnum(e) as u64,
            h.e_shentsize(e) as u64,
            h.e_shnum(e) as u64,
            h.e_shstrndx(e).0 as u64,
        ]);
    }
}

fn parse(data: &[u8], mode: Mode, check: bool) -> object::read::Result<Answer> {
    let mut out = Answer {
        guard: 0,
        bytes: check.then(Vec::new),
    };
    if mode == Mode::Header {
        let h = elf::FileHeader64::<Endianness>::parse(data)?;
        out.header(h, h.endian()?);
        return Ok(out);
    }
    let file = ElfFile64::<Endianness>::parse(data)?;
    let e = file.endian();
    out.header(file.elf_header(), e);
    if mode == Mode::Full {
        for p in file.elf_program_headers() {
            out.record([
                p.p_type(e).0 as u64,
                p.p_flags(e).0 as u64,
                p.p_offset(e),
                p.p_vaddr(e),
                p.p_paddr(e),
                p.p_filesz(e),
                p.p_memsz(e),
                p.p_align(e),
            ]);
        }
    }
    let table = file.elf_section_table();
    for (i, s) in table.enumerate() {
        out.record([
            i.0 as u64,
            s.sh_name(e) as u64,
            s.sh_type(e).0 as u64,
            s.sh_flags(e).0,
            s.sh_addr(e),
            s.sh_offset(e),
            s.sh_size(e),
            s.sh_link(e) as u64,
            s.sh_info(e) as u64,
            s.sh_addralign(e),
            s.sh_entsize(e),
        ]);
        out.blob(table.section_name(e, s)?);
        if mode == Mode::Sections {
            continue;
        }
        if s.sh_type(e) == elf::SHT_SYMTAB {
            let symbols = file.elf_symbol_table();
            for sym in symbols.iter() {
                out.blob(symbols.symbol_name(e, sym)?);
                out.record([
                    sym.st_name(e) as u64,
                    sym.st_bind().0 as u64,
                    sym.st_type().0 as u64,
                    sym.st_other().0 as u64,
                    sym.st_shndx(e).0 as u64,
                    sym.st_value(e),
                    sym.st_size(e),
                ]);
            }
        }
        if mode != Mode::Full {
            continue;
        }
        if let Some((entries, _)) = s.rela(e, data)? {
            for r in entries {
                let info = r.r_info(e, false);
                out.record([
                    r.r_offset(e),
                    info & 0xffff_ffff,
                    info >> 32,
                    r.r_addend(e) as u64,
                ]);
            }
        }
        if s.sh_type(e) == elf::SHT_DYNAMIC {
            let dynamic = file.elf_dynamic_table()?;
            for d in dynamic.iter() {
                out.record([d.tag.0 as u64, d.val]);
                if d.is_string() {
                    out.blob(dynamic.string(d)?);
                }
            }
        }
    }
    if mode == Mode::Full {
        out.blob(file.build_id()?.unwrap_or_default());
    }
    Ok(out)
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

fn check(dir: &Path) -> Result<()> {
    for i in 0..corpus::COUNT {
        let data = fs::read(dir.join(format!("elf-{i:02}.bin")))?;
        if i >= corpus::VALID {
            if parse(&data, Mode::Full, true).is_ok() {
                return Err(format!("elf-{i:02} accepted").into());
            }
            println!("elf-{i:02} rejected");
        } else {
            for (name, mode) in MODES {
                let result = parse(&data, mode, true)?;
                println!(
                    "elf-{i:02} {name} {} {}",
                    sha256(&result.bytes.unwrap())?,
                    result.guard
                );
            }
        }
    }
    Ok(())
}

fn count(sample: Option<&Path>, cmd: &[u8]) -> Result<()> {
    if let Some(dir) = sample {
        File::options()
            .write(true)
            .open(dir.join("perf.ctl"))?
            .write_all(cmd)?;
        let mut got = [0; 5];
        File::open(dir.join("perf.ack"))?.read_exact(&mut got)?;
        if &got != b"ack\n\0" {
            return Err("perf did not acknowledge".into());
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let dir = Path::new(&args[1]).join("corpus");
    let op = args[0].as_str();
    if op == "generate" {
        return Ok(corpus::generate(&dir)?);
    }
    if op == "check" {
        return check(&dir);
    }
    let (_, mode) = MODES
        .into_iter()
        .find(|&(name, _)| name == op)
        .ok_or("unknown operation")?;
    let iters: u64 = args[2].parse()?;
    if iters == 0 {
        return Err("zero iterations".into());
    }
    let inputs = (0..corpus::VALID)
        .map(|i| fs::read(dir.join(format!("elf-{i:02}.bin"))))
        .collect::<std::io::Result<Vec<_>>>()?;
    let sample = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let mut guard = 0u64;
    count(sample, b"enable\n")?;
    let start = Instant::now();
    for _ in 0..iters {
        for data in &inputs {
            guard = guard
                .wrapping_add(parse(std::hint::black_box(data.as_slice()), mode, false)?.guard);
        }
    }
    let ns = start.elapsed().as_nanos();
    count(sample, b"disable\n")?;
    let units = iters * inputs.len() as u64;
    println!("{{\"op\":\"{op}\",\"iters\":{iters},\"units\":{units},\"guard\":{guard},\"kernel_ns\":{ns}}}");
    Ok(())
}
