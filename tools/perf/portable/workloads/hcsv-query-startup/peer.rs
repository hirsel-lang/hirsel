use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

const SEED: u64 = 0x4843_5356;
const SMALL_FILES: usize = 64;
const SMALL_ROWS: usize = 128;
const WARM_ROWS: usize = 250_000;

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn csv_field(s: &str) -> String {
    if s.bytes().any(|b| b == b',' || b == b'"' || b == b'\n' || b == b'\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn row(state: &mut u64, i: usize, columns: usize) -> String {
    let mut fields = Vec::with_capacity(columns);
    for c in 0..columns {
        let r = splitmix(state);
        let value = match c % 8 {
            0 => format!("id-{i}"),
            1 => ((i as i64 * 17 + (r % 31) as i64) - 13).to_string(),
            2 => format!("{:.5}", ((r % 2_000_000) as f64 / 1000.0) - 1000.0),
            3 => ["alpha", "beta", "gamma", "delta"][(r as usize) & 3].to_owned(),
            4 => format!("q,{:x}", r & 0xffff),
            5 => format!("d \"q\" {:x}", r & 0xfff),
            6 => if r % 17 == 0 { String::new() } else { format!("group-{}", r % 23) },
            _ => format!("tail-{}-{}", i % 97, r % 1009),
        };
        fields.push(csv_field(&value));
    }
    format!("{}\n", fields.join(","))
}

fn generate_small(root: &Path) -> io::Result<()> {
    let dir = root.join("fixtures/small");
    fs::create_dir_all(&dir)?;
    for file_no in 0..SMALL_FILES {
        let mut out = File::create(dir.join(format!("fixture-{file_no:02}.csv")))?;
        writeln!(out, "c0,c1,c2,c3,c4,c5,c6,c7,c8,c9,c10,c11")?;
        let mut state = SEED ^ ((file_no as u64) << 32);
        for i in 0..SMALL_ROWS {
            out.write_all(row(&mut state, i, 12).as_bytes())?;
        }
    }
    Ok(())
}

fn generate_warm(root: &Path) -> io::Result<()> {
    let mut out = File::create(root.join("fixtures/warm.csv"))?;
    writeln!(out, "c0,c1,c2,c3,c4,c5,c6,c7,c8,c9,c10,c11,c12,c13,c14,c15")?;
    let mut state = SEED ^ 0xfeed_face;
    for i in 0..WARM_ROWS {
        let r = splitmix(&mut state);
        let values = [
            i.to_string(),
            ((i as i64 * 17 + (r % 31) as i64) - 13).to_string(),
            format!("{:.3}", ((r % 200_000) as f64 / 1000.0) - 100.0),
            ["alpha", "beta", "gamma", "delta"][(r as usize) & 3].to_owned(),
            format!("q,{}", r % 100),
            format!("d \"q\" {}", r % 100),
            if r % 17 == 0 { String::new() } else { format!("g{}", r % 23) },
            ((i as i64) - (r % 1000) as i64).to_string(),
            format!("group-{}", r % 23),
            format!("s{}", r % 31),
            ((r % 100_000) as i64 - 50_000).to_string(),
            format!("t{}", r % 17),
            format!("v{}", i % 97),
            format!("{:.2}", ((r % 10_000) as f64) / 100.0),
            if r % 29 == 0 { String::new() } else { format!("n{}", r % 19) },
            format!("z{}", r % 13),
        ];
        let line = values.iter().map(|value| csv_field(value)).collect::<Vec<_>>().join(",");
        writeln!(out, "{line}")?;
    }
    Ok(())
}

fn generate_negative(root: &Path) -> io::Result<()> {
    let dir = root.join("fixtures/negative");
    fs::create_dir_all(&dir)?;
    for i in 0..32 {
        let body: Vec<u8> = match i % 4 {
            0 => b"c0,c1\n\"unterminated,1\n".to_vec(),
            1 => b"c0,c1\n1,\"broken\"tail\n".to_vec(),
            2 => b"c0,c1\n1,2,3\n".to_vec(),
            _ => b"c0,c1\n\xff,2\n".to_vec(),
        };
        fs::write(dir.join(format!("negative-{i:02}.csv")), body)?;
    }
    Ok(())
}

fn generate(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root.join("fixtures"))?;
    generate_small(root)?;
    generate_warm(root)?;
    generate_negative(root)?;
    Ok(())
}

fn run(bin: &Path, args: &[String], cwd: &Path) -> io::Result<(i32, Vec<u8>, Vec<u8>)> {
    let out = Command::new(bin)
        .args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    Ok((out.status.code().unwrap_or(128), out.stdout, out.stderr))
}

fn hcsv_args(command: &str, file: &Path) -> Vec<String> {
    match command {
        "count" | "headers" => vec![command.to_owned(), file.display().to_string()],
        "select" => vec!["select".into(), "c0,c1,c4".into(), file.display().to_string()],
        "slice" => vec!["slice".into(), "--start".into(), "17".into(), "--len".into(), "29".into(), file.display().to_string()],
        "filter-num" => vec!["filter".into(), "c1".into(), ">".into(), "1000".into(), file.display().to_string()],
        "filter-str" => vec!["filter".into(), "c6".into(), "contains".into(), "group-1".into(), file.display().to_string()],
        "stats-c2" => vec!["stats".into(), "c2".into(), file.display().to_string()],
        _ => vec!["stats".into(), "c1".into(), file.display().to_string()],
    }
}

fn xan_args(command: &str, file: &Path) -> Vec<String> {
    match command {
        "count" => vec!["count".into(), file.display().to_string()],
        "headers" => vec!["headers".into(), "--just-names".into(), file.display().to_string()],
        "select" => vec!["select".into(), "c0,c1,c4".into(), file.display().to_string()],
        "slice" => vec!["slice".into(), "--start".into(), "17".into(), "--len".into(), "29".into(), file.display().to_string()],
        "filter-num" => vec!["filter".into(), "c1 > 1000".into(), file.display().to_string()],
        "filter-str" => vec!["filter".into(), "c6.contains(\"group-1\")".into(), file.display().to_string()],
        "stats-c2" => vec!["stats".into(), "--select".into(), "c2".into(), file.display().to_string()],
        _ => vec!["stats".into(), "--select".into(), "c1".into(), file.display().to_string()],
    }
}

fn stats_match(hirsel: &[u8], xan: &[u8]) -> bool {
    let htext = String::from_utf8_lossy(hirsel);
    let xtext = String::from_utf8_lossy(xan);
    let hline = htext.lines().nth(1).unwrap_or("");
    let xline = xtext.lines().nth(1).unwrap_or("");
    let h: Vec<&str> = hline.split(',').collect();
    let x: Vec<&str> = xline.split(',').collect();
    if h.len() < 5 || x.len() < 11 || h[1] != x[1] {
        return false
    }
    let Ok(hmin) = h[2].parse::<f64>() else { return false };
    let Ok(xmin) = x[9].parse::<f64>() else { return false };
    let Ok(hmax) = h[3].parse::<f64>() else { return false };
    let Ok(xmax) = x[10].parse::<f64>() else { return false };
    let Ok(hsum) = h[4].parse::<f64>() else { return false };
    let Ok(xsum) = x[5].parse::<f64>() else { return false };
    (hmin - xmin).abs() <= 1e-9 * hmin.abs().max(1.0)
        && (hmax - xmax).abs() <= 1e-9 * hmax.abs().max(1.0)
        && (hsum - xsum).abs() <= 1e-6 * hsum.abs().max(1.0)
}

fn verify(root: &Path, hcsv: &Path, xan: &Path) -> io::Result<()> {
    let warm = PathBuf::from("fixtures/warm.csv");
    let mut h_answers = File::create(root.join("answers.hcsv.txt"))?;
    let mut x_answers = File::create(root.join("answers.xan.txt"))?;
    for file_no in 0..SMALL_FILES {
        let file = PathBuf::from(format!("fixtures/small/fixture-{file_no:02}.csv"));
        for command in ["count", "headers", "select", "slice", "filter-num", "filter-str"] {
            let ha = hcsv_args(command, &file);
            let xa = xan_args(command, &file);
            let (hs, ho, he) = run(hcsv, &ha, root)?;
            let (xs, xo, xe) = run(xan, &xa, root)?;
            if hs != 0 || xs != 0 || ho != xo {
                return Err(io::Error::new(io::ErrorKind::Other, format!("oracle mismatch {command} fixture={file_no} h={hs} x={xs} hstderr={} xstderr={}", String::from_utf8_lossy(&he), String::from_utf8_lossy(&xe))));
            }
            writeln!(h_answers, "fixture-{file_no:02}:{command}:{}", String::from_utf8_lossy(&ho).replace('\n', "\\n"))?;
            writeln!(x_answers, "fixture-{file_no:02}:{command}:{}", String::from_utf8_lossy(&xo).replace('\n', "\\n"))?;
        }
        for stats_command in ["stats", "stats-c2"] {
            let (hs, ho, he) = run(hcsv, &hcsv_args(stats_command, &file), root)?;
            let (xs, xo, xe) = run(xan, &xan_args(stats_command, &file), root)?;
            if hs != 0 || xs != 0 || !stats_match(&ho, &xo) {
                return Err(io::Error::new(io::ErrorKind::Other, format!("fixture stats mismatch {stats_command} fixture={file_no} h={hs} x={xs} hstderr={} xstderr={}", String::from_utf8_lossy(&he), String::from_utf8_lossy(&xe))));
            }
            writeln!(h_answers, "fixture-{file_no:02}:{stats_command}:{}", String::from_utf8_lossy(&ho).replace('\n', "\\n"))?;
            writeln!(x_answers, "fixture-{file_no:02}:{stats_command}:{}", String::from_utf8_lossy(&xo).replace('\n', "\\n"))?;
        }
    }
    for command in ["count", "headers", "select", "slice", "filter-num", "filter-str"] {
        let (hs, ho, _) = run(hcsv, &hcsv_args(command, &warm), root)?;
        let (xs, xo, _) = run(xan, &xan_args(command, &warm), root)?;
        if hs != 0 || xs != 0 || ho != xo {
            return Err(io::Error::new(io::ErrorKind::Other, format!("warm oracle mismatch {command} h={hs} x={xs}")));
        }
        writeln!(h_answers, "warm:{command}:{}", String::from_utf8_lossy(&ho).replace('\n', "\\n"))?;
        writeln!(x_answers, "warm:{command}:{}", String::from_utf8_lossy(&xo).replace('\n', "\\n"))?;
    }
    for stats_command in ["stats", "stats-c2"] {
        let (hs, ho, he) = run(hcsv, &hcsv_args(stats_command, &warm), root)?;
        let (xs, xo, xe) = run(xan, &xan_args(stats_command, &warm), root)?;
        if hs != 0 || xs != 0 || !stats_match(&ho, &xo) {
            return Err(io::Error::new(io::ErrorKind::Other, format!("stats mismatch {stats_command} h={hs} x={xs} hstderr={} xstderr={}", String::from_utf8_lossy(&he), String::from_utf8_lossy(&xe))));
        }
        writeln!(h_answers, "warm:{stats_command}:{}", String::from_utf8_lossy(&ho).replace('\n', "\\n"))?;
        writeln!(x_answers, "warm:{stats_command}:{}", String::from_utf8_lossy(&xo).replace('\n', "\\n"))?;
    }
    let mut negative_passes = 0;
    for i in 0..32 {
        let file = PathBuf::from(format!("fixtures/negative/negative-{i:02}.csv"));
        let (ha, xa) = if i < 8 {
            (vec!["select".into(), format!("missing-{i}"), file.display().to_string()], vec!["select".into(), format!("missing-{i}"), file.display().to_string()])
        } else if i < 16 {
            (vec!["filter".into(), "c1".into(), "~".into(), "3".into(), file.display().to_string()], vec!["filter".into(), "c1 ~= 3".into(), file.display().to_string()])
        } else if i < 24 {
            (vec!["select".into(), format!("missing-{i}"), file.display().to_string()], vec!["select".into(), format!("missing-{i}"), file.display().to_string()])
        } else {
            let missing = PathBuf::from(format!("fixtures/does-not-exist-{i}"));
            (vec!["count".into(), missing.display().to_string()], vec!["count".into(), missing.display().to_string()])
        };
        let (hs, _, _) = run(hcsv, &ha, root)?;
        let (xs, _, _) = run(xan, &xa, root)?;
        if hs == 0 || xs == 0 { return Err(io::Error::new(io::ErrorKind::Other, format!("missing path accepted {i} h={hs} x={xs}"))); }
        negative_passes += 1;
    }
    fs::write(root.join("negative.pass"), format!("{negative_passes}/32\n"))?;
    Ok(())
}

fn toggle(ctl: &mut File, ack: &mut File, command: &[u8]) -> io::Result<()> {
    ctl.write_all(command)?;
    let mut reply = [0; 5];
    ack.read_exact(&mut reply)?;
    if &reply != b"ack\n\0" {
        return Err(io::Error::other("unexpected perf acknowledgement"));
    }
    Ok(())
}

fn bench(root: &Path, args: &[String]) -> io::Result<()> {
    let [engine, row, hcsv, xan, flag, ctl, ack] = args else {
        return Err(io::Error::other("expected ENGINE ROW HCSV XAN --perf-fifo CTL ACK"));
    };
    if flag != "--perf-fifo" {
        return Err(io::Error::other("expected --perf-fifo"));
    }
    let bin = match engine.as_str() {
        "hirsel" => hcsv,
        "xan" => xan,
        _ => return Err(io::Error::other("unknown benchmark engine")),
    };
    let command = match row.as_str() {
        "cold-select" | "warm-select" => "select",
        "cold-count" => "count",
        "warm-filter" => "filter-num",
        "warm-stats" => "stats",
        _ => return Err(io::Error::other("unknown benchmark row")),
    };
    let cold = row.starts_with("cold");
    let warm = Path::new("fixtures/warm.csv");
    let bytes = if cold { 0 } else { root.join(warm).metadata()?.len() };
    let mut ctl = File::options().write(true).open(ctl)?;
    let mut ack = File::open(ack)?;
    let mut launches = 0;
    toggle(&mut ctl, &mut ack, b"enable\n")?;
    let start = Instant::now();
    for i in 0..if cold { 501 } else { 1 } {
        let file = if cold {
            PathBuf::from(format!("fixtures/small/fixture-{:02}.csv", i % SMALL_FILES))
        } else {
            warm.to_owned()
        };
        let argv = if engine == "hirsel" { hcsv_args(command, &file) } else { xan_args(command, &file) };
        let (status, out, err) = run(Path::new(bin), &argv, root)?;
        if status != 0 || out.is_empty() {
            return Err(io::Error::other(format!("benchmark child failed {status}: {}", String::from_utf8_lossy(&err))));
        }
        launches += 1;
    }
    let wall_ns = start.elapsed().as_nanos();
    toggle(&mut ctl, &mut ack, b"disable\n")?;
    println!("{{\"engine\":\"{engine}\",\"row\":\"{row}\",\"launches\":{launches},\"bytes\":{bytes},\"wall_ns\":{wall_ns}}}");
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 { eprintln!("usage: peer generate|verify|bench ..."); std::process::exit(2); }
    let root = PathBuf::from(&args[1]);
    match args[2].as_str() {
        "generate" => generate(&root),
        "verify" => verify(&root, &PathBuf::from(&args[3]), &PathBuf::from(&args[4])),
        "bench" => bench(&root, &args[3..]),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown mode")),
    }
}
