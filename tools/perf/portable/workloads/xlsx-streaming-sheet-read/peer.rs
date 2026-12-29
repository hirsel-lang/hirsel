mod corpus;
use calamine::{Data, Range, Reader, Xlsx};
use std::fs::{self, File, OpenOptions};
use std::io::Cursor;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;
fn control(dir: Option<&Path>, cmd: &[u8]) {
    let Some(dir) = dir else { return };
    OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap()
        .write_all(cmd)
        .unwrap();
    let mut ack = [0; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut ack)
        .unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn measure(dir: Option<&Path>, f: impl FnOnce()) -> u128 {
    control(dir, b"enable\n");
    let start = Instant::now();
    f();
    let elapsed = start.elapsed().as_nanos();
    control(dir, b"disable\n");
    elapsed
}

fn sha256(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

fn word(out: &mut Vec<u8>, n: usize) {
    out.extend(u32::try_from(n).unwrap().to_le_bytes());
}
fn frame(out: &mut Vec<u8>, s: &str) {
    word(out, s.len());
    out.extend(s.as_bytes());
}
fn catalog(out: &mut Vec<u8>, names: &[String]) {
    word(out, names.len());
    for (i, s) in names.iter().enumerate() {
        word(out, i);
        frame(out, s);
    }
}
fn number(out: &mut Vec<u8>, x: f64) {
    assert!((0.0..10_000_000.0).contains(&x) && x.fract() == 0.0);
    out.push(b'N');
    frame(out, &(x as u64).to_string());
}
fn grid(out: &mut Vec<u8>, cells: &Range<Data>) {
    let (row, col) = cells.start().unwrap();
    word(out, cells.height() * cells.width());
    for (r, c, v) in cells.cells() {
        word(out, row as usize + r + 1);
        word(out, col as usize + c + 1);
        match v {
            Data::Empty => out.push(b'_'),
            Data::Float(n) => number(out, *n),
            Data::Int(n) => number(out, *n as f64),
            Data::DateTime(dt) => number(out, dt.as_f64()),
            Data::String(s) => {
                out.push(b'S');
                frame(out, s)
            }
            Data::Bool(b) => out.push(if *b { b'T' } else { b'F' }),
            Data::Error(e) => {
                out.push(b'E');
                frame(out, &e.to_string())
            }
            other => panic!("unexpected cell {other:?}"),
        }
    }
}

fn load(root: &Path, id: usize) -> Vec<u8> {
    fs::read(root.join(format!("book-{id}.xlsx"))).unwrap()
}

fn verify(root: &Path) {
    let mut rejected = Vec::new();
    for i in 0..32 {
        let bytes = fs::read(root.join(format!("bad-{i}.xlsx"))).unwrap();
        let result = Xlsx::new(Cursor::new(&bytes[..])).and_then(|mut b| {
            let sheet = b.sheet_names()[0].clone();
            b.worksheet_range(&sheet)
        });
        assert!(result.is_err(), "accepted bad-{i}");
        rejected.push(1u8);
    }
    fs::write(root.join("rejected.bin"), rejected).unwrap();
    for i in 0..16 {
        let bytes = load(root, i);
        let mut book = Xlsx::new(Cursor::new(&bytes[..])).unwrap();
        let names = book.sheet_names();
        let mut out = vec![];
        catalog(&mut out, &names);
        for name in names {
            let cells = book.worksheet_range(&name).unwrap();
            assert_eq!(cells.start(), Some((0, 0)));
            assert_eq!(
                cells.get_size(),
                match i {
                    0..=2 => (50000, 16),
                    3..=9 => (12500, 16),
                    _ => (2048, 8),
                }
            );
            grid(&mut out, &cells);
        }
        fs::write(root.join(format!("grid-{i}.bin")), out).unwrap();
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let op = args[2].as_str();
    let dir = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let mut result = vec![];
    let (ns, units) = match op {
        "generate" => return corpus::generate(root),
        "verify" => return verify(root),
        "open" => {
            let inputs: Vec<_> = (0..16).map(|id| load(root, id)).collect();
            let mut books = Vec::with_capacity(inputs.len());
            let ns = measure(dir, || {
                for bytes in &inputs {
                    books.push(Xlsx::new(Cursor::new(&bytes[..])).unwrap());
                }
            });
            for book in &books {
                catalog(&mut result, &book.sheet_names());
            }
            (ns, books.len())
        }
        "numeric" | "strings" => {
            let bytes = load(root, if op == "numeric" { 0 } else { 3 });
            let mut book = Xlsx::new(Cursor::new(&bytes[..])).unwrap();
            let sheet = book.sheet_names()[0].clone();
            let mut cells = None;
            let ns = measure(dir, || cells = Some(book.worksheet_range(&sheet).unwrap()));
            let cells = cells.unwrap();
            grid(&mut result, &cells);
            (ns, cells.height() * cells.width())
        }
        _ => panic!("unknown row"),
    };
    let digest = sha256(&result);
    println!(r#"{{"op":"{op}","units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
