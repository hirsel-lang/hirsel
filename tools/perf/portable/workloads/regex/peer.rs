use regex_automata::{hybrid, meta, nfa::thompson::pikevm::PikeVM, Input};
use std::io::{Read, Write};
use std::time::Instant;
use std::{ffi::c_void, fs, path::Path};

extern "C" {
    fn prepare(pattern: *const u8, len: usize, jit: i32, start: i32) -> *mut c_void;
    fn search(
        re: *mut c_void,
        s: *const u8,
        len: usize,
        at: usize,
        slots: *mut usize,
    ) -> *const usize;
    fn release(re: *mut c_void);
}

fn toggle(dir: Option<&String>, command: &[u8]) {
    if let Some(dir) = dir {
        let path = Path::new(dir);
        if path.join("perf.ctl").exists() {
            fs::OpenOptions::new()
                .write(true)
                .open(path.join("perf.ctl"))
                .unwrap()
                .write_all(command)
                .unwrap();
            let mut ack = [0; 5];
            fs::File::open(path.join("perf.ack"))
                .unwrap()
                .read_exact(&mut ack)
                .unwrap();
            assert_eq!(&ack, b"ack\n\0");
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = args[0].as_str();
    let pattern = fs::read_to_string(format!("{}.re", args[1])).unwrap();
    let text = fs::read_to_string(format!("{}.txt", args[1])).unwrap();
    let passes: usize = args[2].parse().unwrap();
    assert!(passes > 0);
    let mut units = passes * text.len();
    let mut slots: Vec<usize> = Vec::with_capacity(262144);
    let mut matches = 0;
    let start = || {
        toggle(args.get(3), b"enable\n");
        Instant::now()
    };
    let stop = |t: Instant| {
        let ns = t.elapsed().as_nanos();
        toggle(args.get(3), b"disable\n");
        ns
    };
    let ns;
    match mode {
        "dfa" => {
            let re = hybrid::regex::Regex::builder()
                .dfa(
                    hybrid::dfa::Config::new()
                        .prefilter(None)
                        .cache_capacity(131072),
                )
                .build(&pattern)
                .unwrap();
            let mut cache = re.create_cache();
            let t = start();
            for _ in 0..passes {
                let mut at = 0;
                while let Some(m) = re
                    .try_search(&mut cache, &Input::new(&text).span(at..text.len()))
                    .unwrap()
                {
                    slots.extend([m.start(), m.end()]);
                    at = m.end();
                    matches += 1;
                }
            }
            ns = stop(t);
            let (f, r) = cache.as_parts();
            if Path::new(&args[1]).file_name().unwrap() == "churn" {
                assert!(f.clear_count() > 0);
            }
            if std::env::var_os("SHOW_CLEARS").is_some() {
                eprintln!("{} clears {} {}", args[1], f.clear_count(), r.clear_count());
            }
        }
        "pike" => {
            let vm = PikeVM::builder()
                .configure(PikeVM::config().prefilter(None))
                .build(&pattern)
                .unwrap();
            let mut cache = vm.create_cache();
            let mut cap = vm.create_captures();
            let t = start();
            for _ in 0..passes {
                let mut at = 0;
                loop {
                    vm.search(
                        &mut cache,
                        &Input::new(&text).span(at..text.len()),
                        &mut cap,
                    );
                    let Some(m) = cap.get_match() else { break };
                    for i in 0..cap.group_len() {
                        slots.extend(
                            cap.get_group(i)
                                .map_or([usize::MAX; 2], |s| [s.start, s.end]),
                        );
                    }
                    at = m.end();
                    matches += 1;
                }
            }
            ns = stop(t);
        }
        "captures" => {
            let re = meta::Regex::new(&pattern).unwrap();
            let mut cache = re.create_cache();
            let mut cap = re.create_captures();
            let t = start();
            for _ in 0..passes {
                let mut at = 0;
                loop {
                    re.search_captures_with(
                        &mut cache,
                        &Input::new(&text).span(at..text.len()),
                        &mut cap,
                    );
                    let Some(m) = cap.get_match() else { break };
                    for i in 0..cap.group_len() {
                        slots.extend(
                            cap.get_group(i)
                                .map_or([usize::MAX; 2], |s| [s.start, s.end]),
                        );
                    }
                    at = m.end();
                    matches += 1;
                }
            }
            ns = stop(t);
        }
        "meta" | "compile" => {
            let compile = mode == "compile";
            let build = compile.then(start);
            let mut re = meta::Regex::new(&pattern).unwrap();
            if compile {
                for _ in 1..passes {
                    re = meta::Regex::new(&pattern).unwrap();
                }
                units = passes;
            }
            let elapsed = build.map(stop);
            let mut cache = re.create_cache();
            let t = (!compile).then(start);
            for _ in 0..if compile { 1 } else { passes } {
                let mut at = 0;
                while let Some(m) =
                    re.search_with(&mut cache, &Input::new(&text).span(at..text.len()))
                {
                    slots.extend([m.start(), m.end()]);
                    at = m.end();
                    matches += 1;
                }
            }
            ns = elapsed.or_else(|| t.map(stop)).unwrap();
        }
        "pcre" | "jit" | "pcre-start" | "jit-start" => unsafe {
            let re = prepare(
                pattern.as_ptr(),
                pattern.len(),
                mode.starts_with("jit") as i32,
                mode.ends_with("-start") as i32,
            );
            let t = start();
            for _ in 0..passes {
                let mut at = 0;
                loop {
                    let mut len = 0;
                    let p = search(re, text.as_ptr(), text.len(), at, &mut len);
                    if p.is_null() {
                        break;
                    }
                    let row = std::slice::from_raw_parts(p, len);
                    slots.extend_from_slice(row);
                    at = row[1];
                    matches += 1;
                }
            }
            ns = stop(t);
            release(re);
        },
        _ => panic!("unknown engine"),
    }
    let hash = slots.iter().fold(14695981039346656037u64, |h, &x| {
        (h ^ x as u64).wrapping_mul(1099511628211)
    });
    println!(
        r#"{{"matches":{matches},"slots":{},"hash":"{hash}","units":{units},"kernel_ns":{ns}}}"#,
        slots.len()
    );
}
