use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

type Error = Box<dyn std::error::Error>;

pub(crate) const LOCAL_BUCKET_BIN_ENV: &str = "HIRSEL_LOCAL_BUCKET_BIN";
pub(crate) const JOURNAL_PREFIX: &str = "journals/";
pub(crate) const BUCKET: &str = "fleet-dev";
pub(crate) const REGION: &str = "us-east-1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Profile {
    pub(crate) recover_days: u32,
}

impl Default for Profile {
    fn default() -> Self {
        Self { recover_days: 7 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RoleGrant {
    bucket: String,
    prefix: String,
    read: bool,
    write: bool,
    delete: bool,
    delete_version: bool,
    inspect: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RoleCredential {
    role: String,
    pub(crate) access_key_id: String,
    pub(crate) secret_access_key: String,
    grants: Vec<RoleGrant>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Credentials {
    pub(crate) control: RoleCredential,
    pub(crate) worker: RoleCredential,
    pub(crate) restore: RoleCredential,
}

fn role(name: &str, key: &str, secret: &[u8], grants: &[(&str, [bool; 5])]) -> RoleCredential {
    RoleCredential {
        role: name.to_owned(),
        access_key_id: key.to_owned(),
        secret_access_key: hirsel_core_ids::hex::encode(secret),
        grants: grants
            .iter()
            .map(
                |(prefix, [read, write, delete, delete_version, inspect])| RoleGrant {
                    bucket: BUCKET.to_owned(),
                    prefix: (*prefix).to_owned(),
                    read: *read,
                    write: *write,
                    delete: *delete,
                    delete_version: *delete_version,
                    inspect: *inspect,
                },
            )
            .collect(),
    }
}

impl Credentials {
    fn generate() -> Result<Self, Error> {
        let mut raw = [0u8; 48];
        SystemRandom::new()
            .fill(&mut raw)
            .map_err(|_| "failed to generate local bucket credentials")?;
        const RW: [bool; 5] = [true, true, false, false, false];
        const R: [bool; 5] = [true, false, false, false, false];
        let creds = Self {
            control: role(
                "control",
                "AKIAFLEETCTRL001",
                &raw[0..16],
                &[
                    ("control/", [true, true, true, false, true]),
                    ("", [true, false, false, false, true]),
                ],
            ),
            worker: role(
                "worker",
                "AKIAFLEETWORK001",
                &raw[16..32],
                &[
                    ("place/", [true, true, true, false, false]),
                    (JOURNAL_PREFIX, [true, true, true, false, false]),
                    ("code/", RW),
                    ("packs/", RW),
                ],
            ),
            restore: role(
                "restore",
                "AKIAFLEETREST001",
                &raw[32..48],
                &[("place/", R), ("code/", R), ("packs/", R)],
            ),
        };
        creds.validate()?;
        Ok(creds)
    }

    fn validate(&self) -> Result<(), Error> {
        let [control, worker, restore] = self.all();
        for (a, b) in [(control, worker), (control, restore), (worker, restore)] {
            if a.access_key_id == b.access_key_id || a.secret_access_key == b.secret_access_key {
                return Err(
                    "Fleet dev roles (control, worker, restore) must use distinct credentials"
                        .into(),
                );
            }
        }
        if self
            .worker
            .grants
            .iter()
            .any(|g| g.delete_version || g.inspect)
        {
            return Err(
                "worker role must never hold delete_version or inspect rights (§12.3)".into(),
            );
        }
        if self
            .restore
            .grants
            .iter()
            .any(|g| g.write || g.delete || g.delete_version)
        {
            return Err("restore role must be read-only".into());
        }
        if self.control.grants.iter().any(|g| g.delete_version) {
            return Err("control role must never hold delete_version rights (§12.1)".into());
        }
        Ok(())
    }

    fn all(&self) -> [&RoleCredential; 3] {
        [&self.control, &self.worker, &self.restore]
    }

    fn load_or_create(state: &Path) -> Result<Self, Error> {
        let path = state.join("credentials.json");
        if path.is_file() {
            let creds: Self = serde_json::from_slice(&fs::read(&path)?)?;
            creds.validate()?;
            return Ok(creds);
        }
        let creds = Self::generate()?;
        write_json_durable(&path, &creds)?;
        Ok(creds)
    }
}

fn write_json_durable<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("path has no parent"))?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    fs::set_permissions(staged.path(), fs::Permissions::from_mode(0o600))?;
    serde_json::to_writer_pretty(&mut staged, value)?;
    staged.write_all(b"\n")?;
    staged.as_file().sync_all()?;
    let (_, staged_path) = staged.into_parts();
    hirsel_durable_publish::durable_publish(&staged_path, path)?;
    staged_path.keep()?;
    Ok(())
}

pub(crate) fn find_binary() -> Result<PathBuf, Error> {
    if let Ok(raw) = std::env::var(LOCAL_BUCKET_BIN_ENV)
        && !raw.is_empty()
    {
        let p = PathBuf::from(&raw);
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!("{LOCAL_BUCKET_BIN_ENV} points to missing file {raw}").into());
    }
    if let Ok(path) = crate::operator_cli::installed("local_bucket")
        && path.is_file()
    {
        return Ok(path);
    }
    Err(format!(
        "local_bucket helper binary not found in installation libexec/hirsel/local_bucket (or set {LOCAL_BUCKET_BIN_ENV})"
    )
    .into())
}

pub(crate) fn command(bin: &Path) -> std::process::Command {
    crate::child_env::helper_command(bin)
}

struct BucketChild(Child);

impl BucketChild {
    fn stop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for BucketChild {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) struct LocalBucketProcess {
    child: BucketChild,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pub(crate) endpoint: String,
}

impl LocalBucketProcess {
    pub(crate) fn start(
        state: &Path,
        profile: &Profile,
        bin: &Path,
    ) -> Result<(Self, Credentials), Error> {
        let credentials = Credentials::load_or_create(state)?;
        let process = Self::spawn(bin, &state.join("bucket"), profile, &credentials)?;
        Ok((process, credentials))
    }

    fn spawn(
        bin: &Path,
        bucket_dir: &Path,
        profile: &Profile,
        creds: &Credentials,
    ) -> Result<Self, Error> {
        fs::create_dir_all(bucket_dir)?;
        // The Catalog pins the endpoint in its enrollment seed. A restart must
        // bind the same address, not silently pick a new port if it is busy.
        let port_path = bucket_dir.join("port.json");
        let persisted: Option<u16> = match fs::read(&port_path) {
            Ok(bytes) => {
                let port = serde_json::from_slice(&bytes)?;
                if port == 0 {
                    return Err("local_bucket persisted port must not be zero".into());
                }
                Some(port)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let requested = persisted.unwrap_or(0);
        let bin = std::path::absolute(bin)?;
        let mut cmd = command(&bin);
        // Keep terminal signals to the supervisor from stopping storage
        // before the Places that use it have drained.
        cmd.process_group(0)
            .current_dir(bucket_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        crate::host::kill_with_parent(&mut cmd);
        let mut child = BucketChild(
            cmd.spawn()
                .map_err(|e| format!("failed to spawn local_bucket {}: {e}", bin.display()))?,
        );
        let mut stdin = child
            .0
            .stdin
            .take()
            .ok_or("local_bucket missing stdin pipe")?;
        let stdout_raw = child
            .0
            .stdout
            .take()
            .ok_or("local_bucket missing stdout pipe")?;
        let mut stdout = BufReader::new(stdout_raw);

        writeln!(stdin, "bucket {BUCKET}")?;
        writeln!(stdin, "region {REGION}")?;
        writeln!(stdin, "port {requested}")?;
        writeln!(stdin, "fsync 1")?;
        writeln!(stdin, "recover_days {}", profile.recover_days)?;
        for role in creds.all() {
            writeln!(
                stdin,
                "principal {} {}",
                role.access_key_id, role.secret_access_key
            )?;
            for g in &role.grants {
                let prefix = if g.prefix.is_empty() {
                    "*"
                } else {
                    g.prefix.as_str()
                };
                let bit = |b: bool| if b { '1' } else { '0' };
                writeln!(
                    stdin,
                    "grant {} {} {}{}{}{}{}",
                    g.bucket,
                    prefix,
                    bit(g.read),
                    bit(g.write),
                    bit(g.delete),
                    bit(g.delete_version),
                    bit(g.inspect)
                )?;
            }
        }
        writeln!(stdin, "START")?;
        stdin.flush()?;

        let mut line = String::new();
        if stdout.read_line(&mut line)? == 0 {
            return Err("local_bucket closed its control pipe before READY".into());
        }
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("READY ") else {
            if trimmed.contains("NewStore(") {
                return Err(format!(
                    "local_bucket startup failed for {}: {trimmed}; run `hirsel dev --fresh` or choose a new `--store` directory",
                    bucket_dir.display()
                )
                .into());
            }
            return Err(format!(
                "local_bucket startup failed for {}: {trimmed}",
                bucket_dir.display()
            )
            .into());
        };
        let Some((port_s, ep)) = rest.split_once(' ') else {
            return Err(format!("malformed READY line from local_bucket: {trimmed}").into());
        };
        let port: u16 = port_s.parse()?;
        let endpoint = format!("http://127.0.0.1:{port}");
        if port == 0 || (requested != 0 && requested != port) || ep != endpoint {
            return Err(format!("unexpected local_bucket endpoint in {trimmed}").into());
        }
        if persisted.is_none() {
            write_json_durable(&port_path, &port)?;
        }
        Ok(Self {
            child,
            stdin,
            stdout,
            endpoint,
        })
    }

    pub(crate) fn fence_grants(&mut self) {
        self.child.stop();
    }

    pub(crate) fn stdout_fd(&self) -> RawFd {
        self.stdout.get_ref().as_raw_fd()
    }

    pub(crate) fn command(&mut self, line: &str) -> Result<String, Error> {
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()?;
        let mut reply = String::new();
        let n = self.stdout.read_line(&mut reply)?;
        if n == 0 {
            return Err("local_bucket closed control pipe unexpectedly".into());
        }
        let trimmed = reply.trim().to_owned();
        if let Some(err) = trimmed.strip_prefix("ERR ") {
            return Err(err.to_owned().into());
        }
        Ok(trimmed)
    }
}
