use std::io::{self, Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::{thread, time::Duration};

fn chain(mut prior: u8) -> [u8; 192] {
    let mut log = [0; 192];
    for (i, row) in log.chunks_exact_mut(3).enumerate() {
        let mut child = Command::new("target/node")
            .arg0("node")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&[prior, i as u8])
            .unwrap();
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        out.read_exact(&mut row[..1]).unwrap();
        err.read_exact(&mut row[1..2]).unwrap();
        if i == 63 {
            thread::sleep(Duration::from_millis(5));
            assert!(child.try_wait().unwrap().is_none());
            child.kill().unwrap();
            assert_eq!(child.wait().unwrap().signal(), Some(9));
            row[2] = 137;
        } else {
            row[2] = child.wait().unwrap().code().unwrap() as u8;
        }
        assert_eq!(out.read(&mut [0]).unwrap(), 0);
        assert_eq!(err.read(&mut [0]).unwrap(), 0);
        prior = row[0];
    }
    log
}

fn main() {
    let mut log = Vec::with_capacity(1536);
    let rounds = std::env::args().nth(3).map_or(1, |n| n.parse().unwrap());
    for _ in 0..rounds {
        match std::env::args().nth(1).as_deref() {
            Some("1") => (0..8).for_each(|i| log.extend(chain(i))),
            Some("8") => {
                let jobs: Vec<_> = (0..8).map(|i| thread::spawn(move || chain(i))).collect();
                for job in jobs {
                    log.extend(job.join().unwrap());
                }
            }
            _ => panic!("expected 1 or 8"),
        }
    }
    if std::env::args().nth(2).as_deref() == Some("json") {
        let h = log.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ *b as u64).wrapping_mul(0x100000001b3)
        });
        println!(
            "{{\"bytes\":{},\"units\":{},\"digest\":\"{h}\"}}",
            log.len(),
            log.len() / 3
        );
        return;
    }
    io::stdout().write_all(&log).unwrap();
}
