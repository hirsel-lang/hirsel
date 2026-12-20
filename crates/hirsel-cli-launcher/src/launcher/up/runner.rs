use super::{Error, fs};
use crate::launcher::session::{MAX_FRAME, Reader, Writer};
use hirsel_config_schema::{Config, Limits, PathPart, runner_profile_v1::RunnerProfileV1};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

mod revision;

const STREAM: &[u8] = b"hirsel.runner.install.v1";

#[repr(u32)]
enum Check {
    Hello = 0,
    Limits = 3,
    PageSize = 4,
    Controllers = 7,
    Credentials = 9,
    Render = 11,
    Process = 15,
    Group = 18,
}

struct Planner {
    child: Child,
}

fn toolchain_target(root: &Path, path: &Path) -> Result<PathBuf, Error> {
    let resolved = path.canonicalize()?;
    if !resolved.starts_with(root) {
        return Err(format!(
            "toolchain link leaves the approved installation: {}",
            path.display()
        )
        .into());
    }
    Ok(resolved)
}

fn frame(out: &mut impl Write, body: &[u8]) -> io::Result<()> {
    out.write_all(
        &u32::try_from(body.len())
            .map_err(io::Error::other)?
            .to_le_bytes(),
    )?;
    out.write_all(body)
}

impl Drop for Planner {
    fn drop(&mut self) {
        if let Some(mut out) = self.child.stdin.take() {
            let _ = frame(&mut out, b"done");
        }
        let _ = self.child.wait();
    }
}

impl Planner {
    fn connect(path: &Path) -> Result<Self, Error> {
        let mut plan = Self {
            child: crate::child_env::helper_command(path)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        };
        frame(plan.child.stdin.as_mut().unwrap(), STREAM)?;
        plan.verify(Check::Hello, |_| {})?;
        Ok(plan)
    }

    fn request<T>(
        &mut self,
        kind: Check,
        write: impl FnOnce(&mut Writer),
        tag: u32,
        read: impl FnOnce(&mut Reader<'_>) -> io::Result<T>,
    ) -> Result<T, Error> {
        let mut w = Writer::default();
        w.u32(kind as u32);
        write(&mut w);
        frame(self.child.stdin.as_mut().unwrap(), &w.0)?;
        let input = self.child.stdout.as_mut().unwrap();
        let mut size = [0; 4];
        input.read_exact(&mut size)?;
        let n = u32::from_le_bytes(size) as usize;
        if n > MAX_FRAME {
            return Err("invalid Runner planner frame".into());
        }
        let mut body = vec![0; n];
        input.read_exact(&mut body)?;
        let mut r = Reader::new(&body);
        match r.u32()? {
            1 => return Err(r.string()?.into()),
            got if got == tag => (),
            _ => return Err("unexpected Runner planner decision".into()),
        }
        let result = read(&mut r)?;
        if !r.finished() {
            return Err("trailing Runner planner bytes".into());
        }
        Ok(result)
    }

    fn verify(&mut self, kind: Check, write: impl FnOnce(&mut Writer)) -> Result<(), Error> {
        self.request(kind, write, 0, |_| Ok(()))
    }

    fn profile(&mut self, path: Option<&Path>) -> Result<RunnerProfileV1, Error> {
        let bytes = match path {
            Some(path) => hirsel_config_schema::read_bounded(std::fs::File::open(path)?)?,
            None => b"runner_profile_v1.RunnerProfileV1()".to_vec(),
        };
        let document =
            hirsel_config_schema::decode(&bytes, &[RunnerProfileV1::schema()], Limits::default())
                .map_err(|error| io::Error::other(error.render(path, &bytes)))?;
        let p = RunnerProfileV1::from_value(&document.value).unwrap();
        let fields = document
            .value
            .as_object()
            .unwrap()
            .keys()
            .filter_map(|field| {
                document
                    .literal(&[PathPart::Field(field.clone())])
                    .map(|text| (field, text))
            })
            .collect::<Vec<_>>();
        self.verify(Check::Limits, |w| {
            put_profile(w, &p);
            w.len(fields.len());
            for (field, literal) in fields {
                w.bytes(field.as_bytes());
                w.bytes(literal.as_bytes());
            }
        })?;
        Ok(p)
    }
}

fn put_profile(w: &mut Writer, p: &RunnerProfileV1) {
    for value in [
        p.memory_bytes,
        p.cpu_percent,
        p.scratch_bytes,
        p.scratch_inodes,
        p.tasks,
        p.nofile,
        p.file_bytes,
        p.execution_ms,
        p.custody_ms,
        p.stop_ms,
    ] {
        w.u64(value);
    }
}

impl Planner {
    fn credentials(
        &mut self,
        signing: bool,
        building: bool,
        token: bool,
    ) -> Result<Vec<String>, Error> {
        self.request(
            Check::Credentials,
            |w| {
                w.bool(signing);
                w.bool(building);
                w.bool(token);
            },
            3,
            |r| r.strings(),
        )
    }

    fn render(
        &mut self,
        profile: &RunnerProfileV1,
        exe: &str,
        building: bool,
        signing: bool,
        credentials: &[String],
    ) -> Result<[Option<String>; 6], Error> {
        self.request(
            Check::Render,
            |w| {
                put_profile(w, profile);
                w.bytes(exe.as_bytes());
                w.bool(building);
                w.bool(signing);
                w.strings(credentials);
                for source in [
                    include_str!("supervisor.service"),
                    include_str!("attempt.service"),
                    include_str!("volume.mount"),
                    include_str!("supervisor.rules"),
                ] {
                    w.bytes(source.as_bytes());
                }
            },
            4,
            |r| {
                Ok([
                    Some(r.string()?),
                    r.option(|r| r.string())?,
                    r.option(|r| r.string())?,
                    Some(r.string()?),
                    Some(r.string()?),
                    Some(r.string()?),
                ])
            },
        )
    }
}

#[test]
fn runner_install_plan_preserves_units_limits_and_refusals() {
    let helper = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_TEST_SUPERVISOR").unwrap())
        .join("supervisor")
        .canonicalize()
        .unwrap();
    let mut stale = crate::child_env::helper_command(&helper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let wrong = b"hirsel.runner.install.v0";
    let mut input = stale.stdin.take().unwrap();
    input
        .write_all(&(wrong.len() as u32).to_le_bytes())
        .unwrap();
    input.write_all(wrong).unwrap();
    drop(input);
    let mut bytes = Vec::new();
    stale
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(stale.wait().unwrap().code(), Some(74));
    assert!(bytes.is_empty());

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let link = root.join("supervisor");
    let real = root.join("native");
    std::os::unix::fs::symlink(&helper, &link).unwrap();
    assert_eq!(
        toolchain_target(&root, &link).unwrap_err().to_string(),
        format!(
            "toolchain link leaves the approved installation: {}",
            link.display()
        )
    );
    fs::remove_file(&link).unwrap();
    fs::copy(&helper, &real).unwrap();
    std::os::unix::fs::symlink("native", &link).unwrap();
    let target = toolchain_target(&root, &link).unwrap();
    let mut plan = Planner::connect(&target).unwrap();
    let profile = plan.profile(None).unwrap();
    let plain = plan
        .render(&profile, "/bin/hirsel", false, false, &[])
        .unwrap();
    let attempt = plain[1].as_deref().unwrap();
    assert!(attempt.contains("MemoryMax=2147483648\nMemorySwapMax=0\nCPUQuota=200%\n"));
    assert!(attempt.contains("ExecStart=\"/bin/hirsel\" --remote-test-worker /tmp\n"));
    assert!(!attempt.contains("RestrictSUIDSGID="));
    assert!(plain[2].is_none());
    let path = dir.path().join("profile.hcfg");
    for fields in [
        "cpu_percent: 0",
        "cpu_percent: 0x20",
        "cpu_percent: 1_00",
        "cpu_percent: 20u64",
        "cpu_percent: -1",
        "cpu_percent: 10, cpu_percent: 20",
        "cpu_percent: infinity",
        "scratch_inodes: 1",
        "cpu_quota: 1",
        "file_bytes: 18446744073709551615",
        "execution_ms: 31, custody_ms: 30",
        "stop_ms: 18446744073709552",
        "cpu_percent: 1844674407370956",
    ] {
        fs::write(
            &path,
            format!("runner_profile_v1.RunnerProfileV1({fields})"),
        )
        .unwrap();
        assert!(plan.profile(Some(&path)).is_err(), "{fields}");
    }
    fs::write(
        &path,
        "runner_profile_v1.RunnerProfileV1(execution_ms: 20, custody_ms: 30, cpu_percent: 350)",
    )
    .unwrap();
    let p = plan.profile(Some(&path)).unwrap();
    let credentials = plan.credentials(false, true, true).unwrap();
    let built = plan
        .render(&p, "/opt/@ROLE@/hirsel", true, false, &credentials)
        .unwrap();
    assert!(
        built[0].as_deref().unwrap().contains(
            "LoadCredential=builder-depot-token:/etc/hirsel-runner/builder-depot-token\n"
        )
    );
    assert!(built[1].is_none());
    let build = built[2].as_deref().unwrap();
    assert!(build.contains("ExecStart=\"/opt/@ROLE@/hirsel\" --remote-build-worker /tmp\n"));
    assert!(build.contains("TimeoutStartSec=20ms\n"));
    assert!(build.contains("CPUQuota=350%\n"));
    assert!(build.contains("RestrictSUIDSGID=yes\n"));
    assert_eq!(
        built[4].as_deref().unwrap(),
        "runner_profile_v1.RunnerProfileV1(\n    memory_bytes: 2147483648,\n    cpu_percent: 350,\n    scratch_bytes: 1073741824,\n    scratch_inodes: 65536,\n    tasks: 128,\n    nofile: 512,\n    file_bytes: 1073741824,\n    execution_ms: 20,\n    custody_ms: 30,\n    stop_ms: 3000,\n)\n"
    );
    let names = plan.credentials(true, false, false).unwrap();
    let signed = plan.render(&p, "/bin/hirsel", false, true, &names).unwrap();
    assert!(
        signed[1]
            .as_deref()
            .unwrap()
            .contains("OpenFile=/var/lib/hirsel-runner/collected:test-collection:append\n")
    );
    assert_eq!(
        plan.verify(Check::PageSize, |w| {
            w.u64(4096);
            w.u64(65536);
        })
        .unwrap_err()
        .to_string(),
        "scratch_bytes must be a positive multiple of 65536 on this host"
    );
    assert_eq!(
        plan.verify(Check::Controllers, |w| {
            w.strings(&["cpu".into(), "memory".into(), "pids".into()]);
            w.strings(&["memory".into()]);
        })
        .unwrap_err()
        .to_string(),
        "runner requires the memory cgroup controller in system.slice"
    );
    assert_eq!(
        plan.verify(Check::Group, |w| w.bytes(b"populated 1\n"))
            .unwrap_err()
            .to_string(),
        "RunnerBusy: runner installation or attempt custody is active"
    );
    plan.verify(Check::Group, |w| w.bytes(b"frozen 0\npopulated 0\n"))
        .unwrap();
    assert_eq!(
        plan.verify(Check::Process, |w| {
            w.bytes(b"host");
            w.bytes(b"test-runner");
            w.bytes(b"/wrong.hcfg");
            w.bool(false);
        })
        .unwrap_err()
        .to_string(),
        "RunnerBusy: drain and explicitly stop the pre-profile hirsel-runner.service before conversion"
    );
}
