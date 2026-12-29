mod corpus;
mod suite;
use jsonschema::{Draft, Validator};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

fn fifo(path: Option<&str>, enable: bool) -> std::io::Result<()> {
    let Some(dir) = path else { return Ok(()) };
    let ctl = Path::new(dir).join("perf.ctl");
    if !ctl.exists() {
        return Ok(());
    }
    let mut f = fs::OpenOptions::new().write(true).open(ctl)?;
    f.write_all(if enable { b"enable\n" } else { b"disable\n" })?;
    drop(f);
    let mut ack = fs::OpenOptions::new()
        .read(true)
        .open(Path::new(dir).join("perf.ack"))?;
    let mut got = [0_u8; 5];
    ack.read_exact(&mut got)?;
    if &got != b"ack\n\0" {
        return Err(std::io::Error::other("perf did not acknowledge"));
    }
    Ok(())
}

fn compile(schema: &Value) -> Result<Validator, String> {
    jsonschema::options()
        .with_draft(Draft::Draft202012)
        .build(schema)
        .map_err(|error| error.to_string())
}

fn load(path: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(path.join(name)).unwrap()).unwrap()
}
fn bit(valid: bool) -> u8 {
    if valid { b'1' } else { b'0' }
}
fn verify(base: &Path, schemas: &[Value], cases: &[Value]) {
    let mut trace = vec![];
    assert_eq!(cases.len(), 32);
    for (i, s) in schemas.iter().enumerate() {
        let v = compile(s).unwrap();
        assert_eq!(cases[i].as_array().unwrap().len(), 256);
        trace.push(b'1');
        for (j, x) in cases[i].as_array().unwrap().iter().enumerate() {
            let yes = v.is_valid(x);
            assert_eq!(yes, j % 2 == 0, "generated {i}/{j}");
            assert_eq!(yes, v.validate(x).is_ok());
            trace.push(bit(yes));
        }
    }
    for line in fs::read_to_string(base.join("invalid_schemas.jsonl"))
        .unwrap()
        .lines()
    {
        assert!(compile(&serde_json::from_str(line).unwrap()).is_err());
        trace.push(b'0');
    }
    for group in load(base, "suite.json").as_array().unwrap() {
        let validator = Validator::options()
            .with_draft(Draft::Draft202012)
            .should_validate_formats(group["formats"].as_bool().unwrap())
            .build(&group["schema"])
            .unwrap();
        trace.push(b'1');
        for pair in group["tests"].as_array().unwrap() {
            let yes = validator.is_valid(&pair[0]);
            assert_eq!(pair[1], yes);
            trace.push(bit(yes));
        }
    }
    // The Rust API has no work budget. Check that the input really exceeds
    // the configured envelope before calling the unbounded validator.
    for (i, pair) in load(base, "limits.json")
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let validator = compile(&pair[0]).unwrap();
        let data = &pair[1];
        match i {
            0 | 1 => {
                assert!(validator.is_valid(data));
            }
            2 => {
                assert!(data.pointer(&"/next".repeat(48)).is_some());
                assert!(validator.is_valid(data));
            }
            3 => {
                assert!(data.as_array().unwrap().len() > 1024);
                assert!(validator.is_valid(data));
            }
            _ => panic!("extra control"),
        }
        trace.push(b'1');
    }
    println!("{} {:x}", trace.len(), Sha256::digest(trace));
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap();
    if mode == "generate" {
        corpus::generate();
        suite::generate(Path::new(&args.next().unwrap()));
        return;
    }
    let base = args.next().unwrap_or_else(|| ".".into());
    let base = Path::new(&base);
    let fifo_path = args.next();
    let docs = load(base, "schemas.json");
    let schemas = docs.as_array().unwrap();
    assert_eq!(schemas.len(), 32);
    let cases = if mode == "drop" {
        Value::Null
    } else {
        load(base, "instances.json")
    };
    if mode == "verify" {
        return verify(base, schemas, cases.as_array().unwrap());
    }
    let n = match mode.as_str() {
        "compile" | "drop" => 1024,
        "check" => 8192,
        "deep-ref" => 2048,
        _ => panic!("bad mode"),
    };
    let mut validators = Vec::with_capacity(1024);
    let mut results = Vec::with_capacity(n);
    let batch = |out: &mut Vec<Validator>| {
        for s in schemas {
            out.push(compile(s).unwrap());
        }
    };
    if mode != "compile" {
        for _ in 0..if mode == "drop" { 32 } else { 1 } {
            batch(&mut validators);
        }
    }
    let run = |row: usize, vs: &[Validator], out: &mut Vec<u8>| {
        for x in cases[row].as_array().unwrap() {
            out.push(bit(vs[row].is_valid(x)));
        }
    };
    fifo(fifo_path.as_deref(), true).unwrap();
    let start = Instant::now();
    match mode.as_str() {
        "compile" => {
            for _ in 0..32 {
                batch(&mut validators);
            }
        }
        "drop" => validators.clear(),
        "check" => {
            for i in 0..32 {
                run(i, &validators, &mut results);
            }
        }
        "deep-ref" => {
            for _ in 0..8 {
                run(0, &validators, &mut results);
            }
        }
        _ => unreachable!(),
    }
    let kernel_ns = start.elapsed().as_nanos();
    fifo(fifo_path.as_deref(), false).unwrap();
    if mode == "compile" {
        assert_eq!(validators.len(), n);
        for (i, v) in validators.iter().enumerate() {
            results.push(bit(v.is_valid(&cases[i % 32][i % 2])));
        }
    } else if mode == "drop" {
        assert!(validators.is_empty());
        results.extend_from_slice(&fs::read(base.join("schemas.json")).unwrap());
    } else {
        assert_eq!(results.len(), n);
    }
    let digest = Sha256::digest(results);
    println!(r#"{{"operations":{n},"digest":"{digest:x}","kernel_ns":{kernel_ns}}}"#);
}
