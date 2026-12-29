mod corpus;
mod oracle;
use corpus::*;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

fn sha(bytes: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()[..64].to_owned()
}

struct Window(Option<(File, File)>);

impl Window {
    fn new(args: &[String]) -> Self {
        match args {
            [] => Self(None),
            [flag, ctl, ack] if flag == "--perf-fifo" => Self(Some((
                File::options().write(true).open(ctl).unwrap(),
                File::open(ack).unwrap(),
            ))),
            _ => panic!("expected --perf-fifo CTL ACK"),
        }
    }

    fn toggle(&mut self, command: &[u8]) {
        if let Some((ctl, ack)) = &mut self.0 {
            ctl.write_all(command).unwrap();
            let mut answer = [0; 5];
            ack.read_exact(&mut answer).unwrap();
            assert_eq!(&answer, b"ack\n\0");
        }
    }
}

fn cli(hirsel: bool, path: &str, color: bool) -> Command {
    let mut cmd = Command::new(if hirsel { "./hbat" } else { "./bat" });
    if hirsel {
        let lang = EXT.iter().position(|ext| path.ends_with(ext)).unwrap();
        cmd.args(["-n", "-l", LANGUAGE[lang]]);
    } else {
        cmd.args([
            "--no-config",
            "--decorations=always",
            "--style=numbers",
            "--wrap=never",
            "--theme=TwoDark",
        ]);
    }
    cmd.env_clear()
        .env("LC_ALL", "C")
        .env("TERM", "xterm-256color")
        .arg("--paging=never")
        .arg(if color {
            "--color=always"
        } else {
            "--color=never"
        })
        .arg(path);
    cmd
}

fn success(out: Output, path: &str) -> Vec<u8> {
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{path}: {:?} {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn warm(hirsel: bool, row: &str, window: &mut Window) -> (Vec<u8>, u128) {
    let mut child = Command::new(if hirsel { "./bench" } else { "./peer" })
        .arg(row)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    output.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    let mut raw = Vec::with_capacity(80 << 20);
    window.toggle(b"enable\n");
    let start = Instant::now();
    input.write_all(b"!").unwrap();
    output.read_until(0, &mut raw).unwrap();
    let ns = start.elapsed().as_nanos();
    window.toggle(b"disable\n");
    assert_eq!(raw.pop(), Some(0));
    let streamed = raw.len();
    input.write_all(b"?").unwrap();
    output.read_to_end(&mut raw).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(streamed, if row == "print" { raw.len() } else { 0 });
    (raw, ns)
}

fn report(hirsel: bool, case: &str, units: usize, ns: u128, output: &[u8]) {
    let engine = if hirsel { "hirsel" } else { "bat" };
    let digest = sha(output);
    println!(
        r#"{{"case":"{case}","engine":"{engine}","units":{units},"kernel_ns":{ns},"digest":"{digest}"}}"#
    );
}

fn startup(mut windows: [Window; 2], selected: Option<usize>) {
    let paths: Vec<_> = (0..COLD).map(path).collect();
    for file in &paths {
        assert_eq!(fs::read(file).unwrap().len(), 4096);
    }
    let mut outputs = [Vec::new(), Vec::new()];
    let mut totals = [0; 2];
    for i in 0..LAUNCHES {
        let file = &paths[i % COLD];
        for arm in 0..2 {
            let mut cmd = cli(arm == 0, file, true);
            windows[arm].toggle(b"enable\n");
            let start = Instant::now();
            let out = cmd.output().unwrap();
            totals[arm] += start.elapsed().as_nanos();
            windows[arm].toggle(b"disable\n");
            outputs[arm].extend(success(out, file));
        }
    }
    for arm in 0..2 {
        if selected.is_none_or(|x| x == arm) {
            report(arm == 0, "startup", LAUNCHES, totals[arm], &outputs[arm]);
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "generate" => generate(),
        "oracle" => oracle::check(),
        "pair" => {
            assert_eq!(args.len(), 7);
            startup([Window::new(&args[1..4]), Window::new(&args[4..])], None);
        }
        "bench" => {
            let mut window = Window::new(&args[4..]);
            std::env::set_current_dir(&args[1]).unwrap();
            let arm = match args[2].as_str() {
                "hirsel" => 0,
                "bat" => 1,
                _ => panic!("unknown engine"),
            };
            match args[3].as_str() {
                "startup" => {
                    let mut windows = [Window(None), Window(None)];
                    windows[arm] = window;
                    startup(windows, Some(arm));
                }
                row @ ("render" | "print") => {
                    let (raw, ns) = warm(arm == 0, row, &mut window);
                    report(arm == 0, row, BYTES, ns, &raw);
                }
                _ => panic!("unknown row"),
            }
        }
        _ => panic!("expected generate, oracle, bench or pair"),
    }
}
