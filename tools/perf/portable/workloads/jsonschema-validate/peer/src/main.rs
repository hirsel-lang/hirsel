mod corpus;

use jsonschema::Validator;
use serde_json::Value;
use std::{
    fs::{self, File},
    hint::black_box,
    io::{Read, Write},
    path::Path,
    time::Instant,
};

fn toggle(a: &[String], command: &[u8]) {
    if a.len() == 7 && Path::new(&a[5]).exists() {
        File::options()
            .write(true)
            .open(&a[5])
            .unwrap()
            .write_all(command)
            .unwrap();
        let mut ack = [0; 5];
        File::open(&a[6]).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn compile(files: &[Value], out: &mut Vec<Validator>) {
    for file in files {
        for schema in file["schemas"].as_array().unwrap() {
            out.push(jsonschema::draft202012::new(black_box(schema)).unwrap());
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "generate" {
        return corpus::generate();
    }
    let (folder, row) = (Path::new(&a[1]), a[2].as_str());
    let rounds = a[3].parse::<usize>().unwrap().max(1);
    let read = |name: &str| -> Value {
        serde_json::from_slice(&fs::read(folder.join(format!("{name}.json"))).unwrap()).unwrap()
    };
    if row == "refuse" {
        let schemas = read("refuse");
        for schema in schemas.as_array().unwrap() {
            assert!(
                jsonschema::draft202012::new(schema).is_err(),
                "accepted {schema}"
            );
        }
        return;
    }
    let timed = matches!(row, "compile" | "drop");
    let names = if timed || row == "reject" {
        corpus::FAMILIES.to_vec()
    } else {
        vec![row]
    };
    let files: Vec<Value> = names.iter().map(|n| read(n)).collect();
    let mut schemas = vec![];
    if row != "compile" {
        for _ in 0..if row == "drop" { rounds } else { 1 } {
            compile(&files, &mut schemas);
        }
    }
    let part = if row == "reject" { "invalid" } else { "valid" };
    let sets: Vec<&Vec<Value>> = files
        .iter()
        .flat_map(|f| f[part].as_array().unwrap())
        .map(|s| s.as_array().unwrap())
        .collect();
    let mut units = schemas.len();
    let mut accepted = 0u64;
    toggle(&a, b"enable\n");
    let start = Instant::now();
    if row == "drop" {
        black_box(&mut schemas).clear();
    } else if row == "compile" {
        for _ in 0..rounds {
            compile(&files, &mut schemas);
        }
    } else {
        units = 0;
        for _ in 0..rounds {
            for (schema, docs) in schemas.iter().zip(&sets) {
                for doc in *docs {
                    accepted += schema.validate(black_box(doc)).is_ok() as u64;
                }
                units += docs.len();
            }
        }
    }
    let ns = start.elapsed().as_nanos();
    toggle(&a, b"disable\n");
    if row == "compile" {
        units = schemas.len();
    }
    println!(r#"{{"units":{units},"accepted":{accepted},"kernel_ns":{ns}}}"#);
}
