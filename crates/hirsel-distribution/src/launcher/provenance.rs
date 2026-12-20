use crate::{Code, Failure, ReleaseSource, Result, selection::Release, statements};
use serde::Deserialize;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const REPOSITORY: &str = "hirsel-lang/hirsel";
const LIMIT: u64 = 8 * 1024 * 1024;

pub trait Provenance {
    fn verify(&self, archive: &Path, release: &Release, token: Option<&str>) -> Result<()>;
}

fn refused(release: &Release, reason: impl std::fmt::Display) -> Failure {
    Failure {
        field: Some("verify".into()),
        ..Failure::integrity(format!(
            "{} has no accepted build attestation: {reason}",
            release.asset()
        ))
    }
}

impl Provenance for ReleaseSource {
    fn verify(&self, archive: &Path, release: &Release, token: Option<&str>) -> Result<()> {
        let tag = release.tag.canonical();
        let identity = statements::query(&[b"workflow", tag.as_bytes(), release.host.as_bytes()])
            .map_err(|error| refused(release, error.detail))?;
        let (workflow, source) = std::str::from_utf8(&identity)
            .ok()
            .and_then(|text| text.split_once('\n'))
            .ok_or_else(|| refused(release, "invalid workflow identity"))?;
        let url = format!(
            "https://api.github.com/repos/{REPOSITORY}/attestations/sha256:{}",
            release.archive
        );
        let (body, length) = match self.request(&url, "build attestation", token) {
            Err(e) if e.code == Code::ReleaseMissing => {
                return Err(refused(release, "GitHub lists none for its digest"));
            }
            other => other?,
        };
        #[derive(Deserialize)]
        struct Page {
            attestations: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            bundle: Option<serde_json::Value>,
            bundle_url: Option<String>,
        }
        let unreadable = || refused(release, "GitHub returned an unreadable attestation");
        let bytes = crate::transport::metadata(body, length, LIMIT, "build attestation")?;
        let page: Page = serde_json::from_slice(&bytes).map_err(|_| unreadable())?;
        let mut bundles = tempfile::NamedTempFile::with_suffix(".jsonl")
            .map_err(|e| Failure::filesystem("create attestation scratch", e))?;
        let mut count = 0;
        for entry in page.attestations.into_iter().take(16) {
            // The list names a Snappy block per bundle on a storage host. The
            // credential stays with the list request.
            let bundle = match (entry.bundle, entry.bundle_url) {
                (Some(inline), _) if !inline.is_null() => inline,
                (_, Some(url)) => {
                    let (body, length) = self.get(&url, "build attestation bundle")?;
                    let packed =
                        crate::transport::metadata(body, length, LIMIT, "build attestation")?;
                    unsnap(&packed, LIMIT as usize)
                        .and_then(|json| serde_json::from_slice(&json).ok())
                        .ok_or_else(unreadable)?
                }
                _ => continue,
            };
            writeln!(bundles, "{bundle}")
                .map_err(|e| Failure::filesystem("write attestation scratch", e))?;
            count += 1;
        }
        if count == 0 {
            return Err(refused(release, "GitHub lists none for its digest"));
        }
        bundles
            .flush()
            .map_err(|e| Failure::filesystem("write attestation scratch", e))?;
        #[expect(
            clippy::disallowed_methods,
            reason = "a fixed system tool, run in the caller's own session"
        )]
        let mut command = Command::new("gh");
        command
            .args(["attestation", "verify"])
            .arg(archive)
            .arg("--bundle")
            .arg(bundles.path())
            .args(["--hostname", "github.com", "--repo", REPOSITORY])
            .arg("--signer-workflow")
            .arg(format!("{REPOSITORY}/.github/workflows/{workflow}"))
            .args(["--source-ref", source])
            .args(["--source-digest", &release.commit])
            .env_clear()
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for name in ["PATH", "HOME", "SSL_CERT_FILE", "SSL_CERT_DIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let output = command.output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Failure::input(
                    "verify",
                    "signature+attestation requires the GitHub CLI (gh) on PATH",
                )
            } else {
                Failure::filesystem("run gh attestation verify", e)
            }
        })?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let reason = stderr.lines().rfind(|line| !line.trim().is_empty());
        Err(refused(release, reason.unwrap_or("gh refused it").trim()))
    }
}

fn unsnap(input: &[u8], limit: usize) -> Option<Vec<u8>> {
    statements::query_bounded(&[b"unsnap", input, limit.to_string().as_bytes()], limit).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn snappy_block_elements() {
        let block = [11, 0x08, b'a', b'b', b'c', 0x01, 3, 0x0e, 7, 0];
        assert_eq!(
            super::unsnap(&block, 64).as_deref(),
            Some(&b"abcabcaabca"[..])
        );
        assert_eq!(super::unsnap(&block, 10), None);
        assert_eq!(
            super::unsnap(&[4, 0x08, b'a', b'b', b'c', 0x01, 4], 64),
            None
        );
    }
}
