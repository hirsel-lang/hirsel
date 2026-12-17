use super::{
    BUILD_ATTEMPT, CONFIG, Check, Error, Planner, SUPERVISOR, SYSTEMCTL, TEST_ATTEMPT, VOLUME, fs,
    provision_users, read_system_tool, run,
};
use crate::launcher::up::{is_hirsel_managed_unit, publish_install_file};
use hirsel_durable_publish::sync_dir;
use serde::{Deserialize, Serialize};
use std::fs::{File, TryLockError};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const PROFILE: &str = "profile.hcfg";
const LOCK: &str = "admission.lock";
const RECOVERY: &str = "install-recovery.json";
const INSTALLING: &str = "installing";
const RULES: &str = "/etc/polkit-1/rules.d";
const POLICY: &str = "49-hirsel-runner.rules";
const BUSY: &str = "RunnerBusy: runner installation or attempt custody is active";
type Files<'a> = [(&'a Path, &'static str, u32); 6];
/// Each installed file, or `None` where this role installs none.
type Desired = [Option<String>; 6];

#[derive(Serialize, Deserialize)]
struct Revision {
    units: PathBuf,
    was_active: bool,
    contents: [Option<Vec<u8>>; 6],
}

fn open_fence(dir: &Path) -> io::Result<File> {
    let path = dir.join(LOCK);
    let open = || {
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
    };
    match open() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match publish_install_file(dir, LOCK, b"", 0o644, false) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                other => other?,
            }
            open()
        }
        other => other,
    }
}

fn present(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0 => {
            fs::read(path).map(Some)
        }
        Ok(_) => Err(io::Error::other(format!(
            "expected an operator-owned file at {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn property(unit: &str, name: &str) -> Result<String, Error> {
    read_system_tool(SYSTEMCTL, &["show", "-p", name, "--value", unit])
}

impl Planner {
    fn idle(&mut self, empty: bool) -> Result<(), Error> {
        self.verify(Check::Idle, |w| w.bool(empty))
    }

    fn supervisor(&mut self, replacing: bool, starting: bool) -> Result<bool, Error> {
        if replacing {
            self.idle(property(SUPERVISOR, "Job")?.trim().is_empty())?;
        }
        let state = property(SUPERVISOR, "ActiveState")?;
        let active = self.answer(Check::Supervisor, |w| {
            w.bytes(state.trim().as_bytes());
            w.bool(starting);
        })?;
        if active {
            let pid: std::num::NonZeroU32 = property(SUPERVISOR, "MainPID")?.trim().parse()?;
            let command = crate::host::process_command_line(pid)?;
            let mut args = command.split(|&byte| byte == 0).skip(1);
            self.verify(Check::Process, |w| {
                for _ in 0..3 {
                    w.bytes(args.next().unwrap_or_default());
                }
                w.bool(starting);
            })?;
        } else if replacing && state.trim() == "failed" {
            let command = property(SUPERVISOR, "ExecStart")?;
            self.verify(Check::FailedUnit, |w| w.bytes(command.as_bytes()))?;
        }
        Ok(active)
    }

    fn require_empty_custody(&mut self) -> Result<(), Error> {
        for unit in [TEST_ATTEMPT, BUILD_ATTEMPT, VOLUME] {
            let state = property(unit, "ActiveState")?;
            self.verify(Check::Attempt, |w| w.bytes(state.trim().as_bytes()))?;
            self.idle(property(unit, "Job")?.trim().is_empty())?;
        }
        for unit in [TEST_ATTEMPT, BUILD_ATTEMPT] {
            match fs::read_to_string(format!("/sys/fs/cgroup/system.slice/{unit}/cgroup.events")) {
                Ok(events) => self.verify(Check::Group, |w| w.bytes(events.as_bytes()))?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        for path in [
            "/run/hirsel-runner/input",
            "/run/hirsel-runner/build-input",
            "/var/lib/hirsel-runner/collected",
        ] {
            self.idle(!Path::new(path).try_exists()?)?;
        }
        match fs::read_dir("/run/hirsel-runner") {
            Ok(entries) => {
                for entry in entries {
                    self.idle(entry?.file_name() == LOCK)?;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }

    fn snapshot(
        &mut self,
        files: &Files<'_>,
        desired: &Desired,
    ) -> Result<([Option<Vec<u8>>; 6], bool), Error> {
        let mut previous = std::array::from_fn(|_| None);
        let mut unchanged = true;
        for (i, ((dir, name, _), desired)) in files.iter().zip(desired).enumerate() {
            let path = dir.join(name);
            let old = present(&path)?;
            let same = old.as_deref() == desired.as_deref().map(str::as_bytes);
            let validate = self.answer(Check::Previous, |w| {
                w.bytes(path.to_string_lossy().as_bytes());
                w.bool(old.is_some());
                w.bool(same);
                w.bool(
                    old.as_deref()
                        .is_some_and(|bytes| is_hirsel_managed_unit(name, bytes)),
                );
                w.bool(*name == PROFILE);
            })?;
            if validate {
                self.profile(Some(&path))?;
            }
            previous[i] = old;
            unchanged &= same;
        }
        Ok((previous, unchanged))
    }
}

fn remove(dir: &Path, name: &str) -> io::Result<()> {
    match fs::remove_file(dir.join(name)) {
        Ok(()) => sync_dir(dir),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn guard(config: &Path) -> io::Result<()> {
    if !config.join(INSTALLING).try_exists()? {
        publish_install_file(config, INSTALLING, b"", 0o600, false)?;
    }
    Ok(())
}

fn start(plan: &mut Planner) -> Result<(), Error> {
    run(SYSTEMCTL, &["start", SUPERVISOR])?;
    plan.supervisor(false, true)?;
    Ok(())
}

fn restore(plan: &mut Planner, files: &Files<'_>, old: &Revision) -> Result<(), Error> {
    let config = Path::new(CONFIG);
    guard(config)?;
    if property(SUPERVISOR, "ActiveState")?.trim() != "inactive"
        || !property(SUPERVISOR, "Job")?.trim().is_empty()
    {
        run(SYSTEMCTL, &["stop", SUPERVISOR])?;
    }
    // Restore the supervisor last. Its on-disk activation condition guards
    // a reboot while the attempt unit and installed profile are being restored.
    for ((dir, name, mode), contents) in files.iter().zip(&old.contents).rev() {
        match contents {
            Some(contents) => {
                publish_install_file(dir, name, contents, *mode, dir.join(name).try_exists()?)?
            }
            None => remove(dir, name)?,
        }
    }
    run(SYSTEMCTL, &["daemon-reload"])?;
    remove(config, INSTALLING)?;
    if old.was_active {
        start(plan)?;
    }
    remove(config, RECOVERY)?;
    Ok(())
}

pub(super) fn install(plan: &mut Planner, units: &Path, desired: Desired) -> Result<(), Error> {
    let units = units.canonicalize()?;
    let config = Path::new(CONFIG);
    let files = [
        (units.as_path(), SUPERVISOR, 0o644),
        (units.as_path(), TEST_ATTEMPT, 0o644),
        (units.as_path(), BUILD_ATTEMPT, 0o644),
        (units.as_path(), VOLUME, 0o644),
        (config, PROFILE, 0o600),
        (Path::new(RULES), POLICY, 0o644),
    ];
    let lock = open_fence(config)?;
    let meta = lock.metadata()?;
    plan.verify(Check::Fence, |w| {
        w.bool(meta.is_file());
        w.u32(meta.uid());
        w.u32(meta.mode());
        w.u64(meta.nlink());
    })?;
    let recovery = config.join(RECOVERY);
    match lock.try_lock_shared() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(BUSY.into()),
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    if !recovery.try_exists()?
        && plan.snapshot(&files, &desired)?.1
        && plan.supervisor(false, false)?
    {
        return Ok(());
    }
    lock.unlock()?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(BUSY.into()),
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    let mut was_active = plan.supervisor(true, false)?;
    if let Some(bytes) = present(&recovery)? {
        let old: Revision = serde_json::from_slice(&bytes)?;
        plan.verify(Check::Recovery, |w| {
            w.bytes(old.units.to_string_lossy().as_bytes());
            w.bool(old.units == units);
        })?;
        plan.require_empty_custody()?;
        restore(plan, &files, &old)?;
        was_active = plan.supervisor(true, false)?;
    }
    let (previous, unchanged) = plan.snapshot(&files, &desired)?;
    plan.require_empty_custody()?;
    if unchanged {
        if !was_active {
            start(plan)?;
        }
        return Ok(());
    }
    provision_users()?;
    let old = Revision {
        units: units.clone(),
        was_active,
        contents: previous,
    };
    publish_install_file(config, RECOVERY, &serde_json::to_vec(&old)?, 0o600, false)?;
    let update = (|| -> Result<(), Error> {
        guard(config)?;
        if was_active {
            run(SYSTEMCTL, &["stop", SUPERVISOR])?;
        }
        for ((dir, name, mode), contents) in files.iter().zip(&desired) {
            let path = dir.join(name);
            match contents {
                Some(contents) => {
                    publish_install_file(dir, name, contents.as_bytes(), *mode, path.try_exists()?)?
                }
                None => remove(dir, name)?,
            }
        }
        run(SYSTEMCTL, &["daemon-reload"])?;
        for ((_, unit, _), _) in files[..4]
            .iter()
            .zip(&desired)
            .filter(|(_, contents)| contents.is_some())
        {
            let loaded = property(unit, "FragmentPath")?;
            let loaded = Path::new(loaded.trim()).canonicalize()?;
            plan.verify(Check::Loaded, |w| {
                w.bytes(unit.as_bytes());
                w.bool(loaded == units.join(unit));
            })?;
        }
        remove(config, INSTALLING)?;
        start(plan)?;
        run(SYSTEMCTL, &["enable", SUPERVISOR])?;
        remove(config, RECOVERY)?;
        Ok(())
    })();
    if let Err(error) = update {
        restore(plan, &files, &old).map_err(|recovery| {
            format!("{error}; Runner installation recovery failed: {recovery}")
        })?;
        return Err(error);
    }
    Ok(())
}

#[test]
fn runner_profile_drain_fence_keeps_one_inode() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let installer = open_fence(dir).unwrap();
    let supervisor = open_fence(dir).unwrap();
    let inode = installer.metadata().unwrap().ino();
    supervisor.try_lock_shared().unwrap();
    assert!(matches!(
        installer.try_lock(),
        Err(TryLockError::WouldBlock)
    ));
    drop(supervisor);
    installer.try_lock().unwrap();
    publish_install_file(dir, PROFILE, b"other profile", 0o600, false).unwrap();
    let supervisor = open_fence(dir).unwrap();
    assert_eq!(supervisor.metadata().unwrap().ino(), inode);
    assert!(matches!(
        supervisor.try_lock_shared(),
        Err(TryLockError::WouldBlock)
    ));
    drop(installer);
    supervisor.try_lock_shared().unwrap();
}
