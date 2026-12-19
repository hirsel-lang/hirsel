use super::{Error, fs, read_system_tool, run, unit_exe};
use crate::launcher::session::{MAX_FRAME, Reader, Writer};
use hirsel_config_schema::{Config, Limits, PathPart, runner_profile_v1::RunnerProfileV1};
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const SUPERVISOR: &str = "hirsel-runner.service";
const TEST_ATTEMPT: &str = "hirsel-test-attempt.service";
const BUILD_ATTEMPT: &str = "hirsel-build-attempt.service";
const VOLUME: &str = "run-hirselwork.mount";
const CONFIG: &str = "/etc/hirsel-runner";
const SYSTEMCTL: &str = "/usr/bin/systemctl";

mod revision;

const STREAM: &[u8] = b"hirsel.runner.install.v1";

#[repr(u32)]
enum Check {
    Hello,
    OtherState,
    OtherUnit,
    Limits,
    PageSize,
    Rlimits,
    Slice,
    Controllers,
    Roles,
    Credentials,
    Permissions,
    Render,
    Fence,
    Idle,
    Supervisor,
    Process,
    FailedUnit,
    Attempt,
    Group,
    Previous,
    Recovery,
    Loaded,
}

pub(super) struct Planner {
    child: Child,
    root: PathBuf,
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
    pub(super) fn open() -> Result<Self, Error> {
        let exe = hirsel_host_tools::compiler_executable()?;
        let install = hirsel_code_admission::installation::Installed::discover(&exe)?
            .ok_or("install the target-native Hirsel toolchain before provisioning a runner")?;
        let path = toolchain_target(&install.root, &install.libexec("supervisor"))?;
        for component in path.ancestors() {
            operator_owned(component)?;
        }
        Self::connect(&path, install.root)
    }

    fn connect(path: &Path, root: PathBuf) -> Result<Self, Error> {
        let mut plan = Self {
            root,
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

    fn answer(&mut self, kind: Check, write: impl FnOnce(&mut Writer)) -> Result<bool, Error> {
        self.request(kind, write, 2, |r| r.bool())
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

pub fn load_profile(path: &Path) -> Result<RunnerProfileV1, Error> {
    Planner::open()?.profile(Some(path))
}

fn operator_owned(path: &Path) -> Result<(), Error> {
    let meta = fs::symlink_metadata(path)?;
    if meta.uid() != 0 || meta.mode() & 0o022 != 0 || !(meta.is_dir() || meta.is_file()) {
        return Err(format!(
            "expected an operator-owned file or directory at {}",
            path.display()
        )
        .into());
    }
    Ok(())
}

fn provision_users() -> Result<(), Error> {
    #[expect(
        clippy::disallowed_methods,
        reason = "a fixed system tool, run in the operator's own session"
    )]
    let mut add = Command::new("/usr/bin/systemd-sysusers")
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()?;
    let wrote = add.stdin.take().unwrap().write_all(
        b"u hirsel-test - \"Hirsel test compiler\"\nu hirsel-build - \"Hirsel build compiler\"\nu hirsel-runner - \"Hirsel runner supervisor\"\n",
    );
    let status = add.wait()?;
    wrote?;
    if !status.success() {
        return Err("systemd-sysusers could not provision runner identities".into());
    }
    Ok(())
}

impl Planner {
    pub(super) fn check_role(&mut self, dir: &Path, runner: bool) -> Result<(), Error> {
        let (state, units): (_, &[&str]) = if runner {
            (
                super::STATE,
                &[
                    "hirsel.service",
                    "hirsel-fleet-control.service",
                    "hirsel-http.socket",
                    "hirsel-https.socket",
                    "hirsel-quic.socket",
                ],
            )
        } else {
            (
                "/var/lib/hirsel-runner",
                &[SUPERVISOR, TEST_ATTEMPT, BUILD_ATTEMPT, VOLUME],
            )
        };
        let present = Path::new(state).try_exists()?;
        self.verify(Check::OtherState, |w| {
            w.bytes(state.as_bytes());
            w.bool(present);
        })?;
        for unit in units {
            #[expect(
                clippy::disallowed_methods,
                reason = "a fixed system tool, run in the operator's own session"
            )]
            let show = Command::new("/usr/bin/systemctl")
                .args(["show", "-p", "LoadState", "--value", unit])
                .output()?;
            self.verify(Check::OtherUnit, |w| {
                w.bytes(unit.as_bytes());
                w.bool(fs::symlink_metadata(dir.join(unit)).is_ok());
                w.bytes(&show.stdout);
            })?;
        }
        Ok(())
    }

    pub(super) fn install(
        &mut self,
        dir: &Path,
        exe: &Path,
        profile_path: Option<&Path>,
    ) -> Result<(), Error> {
        let profile = self.profile(profile_path)?;
        self.host_limits(&profile)?;
        for path in exe
            .ancestors()
            .chain(Path::new("/etc/hirsel-runner").ancestors())
        {
            operator_owned(path)?;
        }
        let mut directories = vec![self.root.clone()];
        while let Some(dir) = directories.pop() {
            for entry in fs::read_dir(dir)? {
                let path = entry?.path();
                if fs::symlink_metadata(&path)?.is_symlink() {
                    toolchain_target(&self.root, &path)?;
                } else {
                    operator_owned(&path)?;
                    if path.is_dir() {
                        directories.push(path);
                    }
                }
            }
        }
        let config = Path::new(CONFIG);
        let signing = config.join("verdict.hcfg").try_exists()?;
        let building = config.join("builder.hcfg").try_exists()?;
        self.verify(Check::Roles, |w| {
            w.bool(signing);
            w.bool(building);
        })?;
        let token = (signing && config.join("depot-token").try_exists()?)
            || (building && config.join("builder-depot-token").try_exists()?);
        let credentials = self.credentials(signing, building, token)?;
        for name in ["tokens", "tls.pem", "tls.key"]
            .into_iter()
            .chain(credentials.iter().map(String::as_str))
        {
            let path = config.join(name);
            let meta =
                fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            self.verify(Check::Permissions, |w| {
                w.bytes(name.as_bytes());
                w.bool(meta.is_file());
                w.u32(meta.uid());
                w.u32(meta.mode());
            })?;
        }
        let desired = self.render(&profile, &unit_exe(exe)?, building, signing, &credentials)?;
        revision::install(self, dir, desired)
    }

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

    fn host_limits(&mut self, profile: &RunnerProfileV1) -> Result<(), Error> {
        // SAFETY: sysconf reads the host's fixed page size without pointer arguments.
        let page_size = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) })?;
        self.verify(Check::PageSize, |w| {
            w.u64(profile.scratch_bytes);
            w.u64(page_size);
        })?;
        let nr_open = crate::host::system_nofile_limit()?;
        self.verify(Check::Rlimits, |w| {
            w.u64(profile.nofile);
            w.u64(profile.file_bytes);
            w.u64(nr_open);
            w.u64(libc::RLIM_INFINITY);
        })?;
        let slice = read_system_tool(
            SYSTEMCTL,
            &["show", "-p", "ControlGroup", "--value", "system.slice"],
        )?;
        self.verify(Check::Slice, |w| w.bytes(slice.trim().as_bytes()))?;
        let controllers = fs::read_to_string("/sys/fs/cgroup/system.slice/cgroup.controllers")?;
        let disabled = read_system_tool(
            SYSTEMCTL,
            &[
                "show",
                "-p",
                "DisableControllers",
                "--value",
                "system.slice",
            ],
        )?;
        self.verify(Check::Controllers, |w| {
            for words in [controllers, disabled] {
                w.len(words.split_whitespace().count());
                for word in words.split_whitespace() {
                    w.bytes(word.as_bytes());
                }
            }
        })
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
    let mut plan = Planner::connect(&target, root).unwrap();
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
