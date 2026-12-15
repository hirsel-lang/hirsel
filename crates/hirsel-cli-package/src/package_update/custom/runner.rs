use super::*;
use std::io::{Read, Seek};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(super) struct Budget {
    pub candidates: u64,
    pub work: u64,
    pub bytes: u64,
    pub used: u64,
    pub limits: [u64; 4],
    pub exhausted: bool,
    start: Instant,
}

impl Budget {
    pub fn new(opts: &Options) -> Result<Self> {
        let limits: [u64; 4] = opts
            .budget
            .as_deref()
            .unwrap_or("16,128,300,67108864")
            .split(',')
            .map(str::parse)
            .collect::<std::result::Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "Expected four budget values.")?;
        let [candidates, work, _, bytes] = limits;
        Ok(Self {
            candidates,
            work,
            bytes,
            limits,
            exhausted: false,
            used: 0,
            start: Instant::now(),
        })
    }
    pub fn expired(&mut self) -> bool {
        self.exhausted |= self.start.elapsed().as_secs() >= self.limits[2];
        self.exhausted
    }
    pub fn run(&mut self, root: &Path, args: &[&str]) -> Result<Value> {
        if self.used >= self.work || self.expired() {
            self.exhausted = true;
            return Err("Trial budget exhausted.".into());
        }
        self.used += 1;
        let mut stdout = tempfile::tempfile()?;
        let mut stderr = tempfile::tempfile()?;
        let mut child = Command::new(std::env::current_exe()?)
            .args(args)
            .current_dir(root.join("work"))
            .env_clear()
            .env("HOME", root)
            .env("HIRSEL_NO_RESIDENT", "1")
            .env("HIRSEL_CACHE_DIR", root)
            .stdin(Stdio::null())
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?)
            .spawn()?;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if self.expired() || stdout.metadata()?.len() + stderr.metadata()?.len() > self.bytes {
                self.exhausted = true;
                let _ = child.kill();
                child.wait()?;
                return Err("Trial time or output budget exhausted.".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let read = |file: &mut fs::File| -> Result<String> {
            file.rewind()?;
            let mut s = String::new();
            file.take(self.bytes).read_to_string(&mut s)?;
            Ok(s)
        };
        let out = read(&mut stdout)?;
        let err = read(&mut stderr)?;
        let result = serde_json::from_str::<Value>(&out).unwrap_or_else(|_| json!({"output":out}));
        Ok(json!({"success":status.success(),"result":result,"diagnostic":err}))
    }
}

pub(super) fn verified(run: &Value) -> bool {
    let result = &run["result"]["result"];
    let Some(rows) = result["tests"].as_array() else {
        return false;
    };
    run["success"] == true
        && !rows.is_empty()
        && result["summary"]["passed"] == rows.len()
        && ["failed", "cached", "timed_out", "not_run"]
            .iter()
            .all(|k| result["summary"][k] == 0)
        && rows.iter().all(|row| {
            row["passed"] == true && row["source"] == "executed" && row["not_run"] != true
        })
}

pub(super) fn trial(
    state: &Tree,
    source: &Tree,
    stock: bool,
    cases: &[String],
    budget: &mut Budget,
) -> Result<(Tree, Value)> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let (mut output, graph) = resolve::prepare(state, source, stock, root)?;
    let dir = root.join("work");
    for key in ["hirsel.lock", "hirsel.test.lock"] {
        if let Some(blob) = output.0.get(key) {
            fs::write(dir.join(key), &blob.bytes)?;
        }
    }
    let before = Tree::read(&dir, budget.bytes)?;
    let check = budget.run(root, &["check", ".", "--frozen"])?;
    let tests = if check["success"] == true {
        budget.run(
            root,
            &[
                "test",
                "consumer",
                "--frozen",
                "--backend",
                "eval",
                "--rerun",
                "--no-cache-write",
                "--json",
            ],
        )?
    } else {
        Value::Null
    };
    let mut observations = Vec::new();
    let mut unavailable = vec![];
    for case in cases {
        let mut pair = vec![];
        if check["success"] == true {
            for _ in 0..2 {
                let value =
                    budget.run(root, &["eval", case, "--in-package", "consumer", "--json"])?;
                let answer = &value["result"];
                if value["success"] == true
                    && answer["receipt"]["status"] == "complete"
                    && answer["value"].is_string()
                {
                    pair.push(answer["value"].clone());
                } else {
                    unavailable.push(json!({"input":case,"reason":value}));
                }
            }
        }
        if pair.len() == 2 && pair[0] != pair[1] {
            unavailable.push(json!({"input":case,"unstable":pair}));
        }
        observations.push(if pair.len() == 2 && pair[0] == pair[1] {
            pair.remove(0)
        } else {
            Value::Null
        });
    }
    if Tree::read(&dir, budget.bytes)? != before {
        return Err("The checked tree changed during execution.".into());
    }
    if root.join("packages").exists() {
        output.replace(
            "packages",
            &Tree::read(&root.join("packages"), budget.bytes)?,
        );
    }
    let passed = verified(&tests) && observations.iter().all(|v| !v.is_null());
    Ok((
        output,
        json!({"graph":graph,"passed":passed,"check":check,"tests":tests,"observations":observations,"unavailable_observations":unavailable}),
    ))
}
