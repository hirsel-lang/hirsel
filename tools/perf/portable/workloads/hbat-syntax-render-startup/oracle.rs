use super::*;
use std::fmt::Write as _;

fn numbered(source: &str) -> String {
    let mut result = String::new();
    for (i, line) in source.lines().enumerate() {
        writeln!(result, "{:4} {line}", i + 1).unwrap();
    }
    result
}

fn equal(actual: &[u8], expected: &[u8], label: &str) {
    if actual != expected {
        let i = actual
            .iter()
            .zip(expected)
            .position(|(a, b)| a != b)
            .unwrap_or(actual.len().min(expected.len()));
        panic!(
            "{label}: first difference at byte {i}, lengths {} and {}",
            actual.len(),
            expected.len()
        );
    }
}

fn sgr(raw: &[u8]) -> (Vec<u8>, Vec<bool>, usize) {
    let mut text = Vec::new();
    let mut painted = Vec::new();
    let mut active = false;
    let mut resets = 0;
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == 27 {
            assert_eq!(raw[i + 1], b'[');
            let start = i + 2;
            i = start;
            while raw[i].is_ascii_digit() || raw[i] == b';' {
                i += 1;
            }
            assert_eq!(raw[i], b'm');
            let code = &raw[start..i];
            if code == b"0" {
                assert!(active, "orphan reset");
                active = false;
                resets += 1;
            } else {
                assert!(!active, "missing reset");
                assert!(
                    matches!(code, b"34" | b"90" | b"33")
                        || code
                            .strip_prefix(b"38;5;")
                            .is_some_and(|s| std::str::from_utf8(s).unwrap().parse::<u8>().is_ok()),
                    "unexpected SGR {:?}",
                    String::from_utf8_lossy(code)
                );
                active = true;
            }
        } else {
            assert!(raw[i] != b'\n' || !active, "style crosses a line");
            text.push(raw[i]);
            painted.push(active);
        }
        i += 1;
    }
    assert!(!active && resets > 0);
    (text, painted, resets)
}

fn structure(text: &[u8], painted: &[bool], gutter: bool) -> (usize, usize) {
    let mut lines = 0;
    let mut tokens = 0;
    let mut offset = 0;
    for line in text.split_inclusive(|&b| b == b'\n') {
        lines += 1;
        let mut i = if gutter {
            line.iter().position(u8::is_ascii_digit).unwrap()
        } else {
            0
        };
        if gutter {
            while line[i].is_ascii_digit() {
                i += 1;
            }
            assert_eq!(line[i], b' ');
            i += 1;
        }
        let mut keyword = false;
        while i < line.len() {
            if line[i].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            tokens += 1;
            let start = i;
            let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 128;
            if word(line[i]) {
                while i < line.len() && word(line[i]) {
                    i += 1;
                }
                if !keyword {
                    assert!(matches!(
                        &line[start..i],
                        b"let"
                            | b"if"
                            | b"return"
                            | b"true"
                            | b"false"
                            | b"class"
                            | b"SELECT"
                            | b"for"
                    ));
                    assert!(
                        painted[offset + start..offset + i].iter().all(|&b| b),
                        "unpainted token on line {lines}"
                    );
                    keyword = true;
                }
            } else if line[i] == b'\\'
                || line[i..].starts_with(b"//")
                || line[i..].starts_with(b"/*")
                || line[i..].starts_with(b"*/")
                || line[i..].starts_with(b"--")
            {
                i += 2;
            } else {
                i += 1;
            }
        }
        assert!(keyword);
        offset += line.len();
    }
    (lines, tokens)
}

fn negatives() {
    for i in 0..8 {
        let path = format!("inputs/missing{i}.rs");
        assert!(!std::path::Path::new(&path).exists());
        for h in [true, false] {
            let out = cli(h, &path, true).output().unwrap();
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
        }
        let path = format!("inputs/bad{i}.rs");
        let bytes = fs::read(&path).unwrap();
        let fallback = numbered(&String::from_utf8_lossy(&bytes));
        assert!(fallback.contains('�'));
        let mut results = Vec::new();
        for h in [true, false] {
            let raw = success(cli(h, &path, true).output().unwrap(), &path);
            let (text, _, _) = sgr(&raw);
            if h || i < 4 {
                equal(&text, fallback.as_bytes(), &path);
            } else {
                let warning = std::str::from_utf8(&text).unwrap();
                assert!(warning.starts_with("[bat warning]: Binary content from file '"));
                assert!(
                    warning.contains(&path)
                        && !warning.contains("let x")
                        && !warning.contains('\0')
                );
            }
            results.push(sha(&raw));
        }
        println!("{path} {} {} missing{i}.rs exit=1", results[0], results[1]);
    }
}

pub fn check() {
    let mut cold = [Vec::new(), Vec::new()];
    let mut bundle = Vec::new();
    let mut warm_tokens = 0;
    println!("file lines tokens hbat_resets bat_resets numbered_sha256 hbat_sha256 bat_sha256");
    for i in 0..COLD + EXT.len() {
        let file = path(i);
        let source = fs::read_to_string(&file).unwrap();
        let plain = numbered(&source);
        let expected = structure(source.as_bytes(), &vec![true; source.len()], false);
        if i < COLD {
            assert_eq!((source.len(), expected.0), (4096, 120));
        } else {
            bundle.extend_from_slice(source.as_bytes());
            warm_tokens += expected.1;
        }
        let mut opens = [0; 2];
        let mut digests = Vec::new();
        for arm in 0..2 {
            let h = arm == 0;
            let actual = success(cli(h, &file, false).output().unwrap(), &file);
            equal(&actual, plain.as_bytes(), &file);
            let raw = success(cli(h, &file, true).output().unwrap(), &file);
            let (text, painted, resets) = sgr(&raw);
            equal(&text, &actual, &file);
            assert_eq!(structure(&text, &painted, true), expected, "{file}");
            opens[arm] = resets;
            digests.push(sha(&raw));
            if i < COLD {
                cold[arm].push(raw);
            }
        }
        println!(
            "{file} {} {} {} {} {} {} {}",
            expected.0,
            expected.1,
            opens[0],
            opens[1],
            sha(plain.as_bytes()),
            digests[0],
            digests[1]
        );
    }
    assert_eq!(bundle.len(), BYTES);
    println!("bundle {} {warm_tokens} {}", LINES, sha(&bundle));
    negatives();
    for (arm, files) in cold.iter().enumerate() {
        let launches: Vec<u8> = (0..LAUNCHES)
            .flat_map(|i| files[i % COLD].iter().copied())
            .collect();
        let name = if arm == 0 { "hirsel" } else { "bat" };
        println!("startup {name} {LAUNCHES} {}", sha(&launches));
        let (render, _) = warm(arm == 0, "render", &mut Window(None));
        let (text, painted, resets) = sgr(&render);
        equal(&text, &bundle, name);
        assert_eq!(structure(&text, &painted, false), (LINES, warm_tokens));
        let (print, _) = warm(arm == 0, "print", &mut Window(None));
        equal(&print, &render, name);
        println!("warm {name} {} {resets} {}", render.len(), sha(&render));
    }
}
