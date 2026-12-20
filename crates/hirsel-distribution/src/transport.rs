use crate::{
    ArchiveLimits, Code, Digest, Failure, Result, Tag, fsx, selection::Release, statements::Class,
};
use rustix::fs::{Mode, OFlags, open, openat};
use sha2::{Digest as _, Sha256};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};
use ureq::{Agent, http::Uri};

const TAGGED_ASSETS: &str = "https://github.com/hirsel-lang/hirsel/releases/download";
const ROLLING_ASSETS: &str = "https://dl.hirsel.ai/assets";

struct Body {
    reader: Box<dyn Read>,
    length: Option<u64>,
    offset: u64,
}

enum Assets {
    Published,
    Https(String),
    Directory {
        path: PathBuf,
        pinned: OnceLock<File>,
    },
}

pub struct ReleaseSource {
    assets: Assets,
    agent: OnceLock<std::result::Result<Agent, String>>,
}

// Load platform trust lazily. Neither local mirrors nor retained generations
// need a usable online trust store.
fn release_agent() -> std::result::Result<Agent, String> {
    use ureq::tls::{Certificate, RootCerts, TlsConfig};
    let loaded = rustls_native_certs::load_native_certs();
    let (anchors, ignored) =
        rustls::RootCertStore::empty().add_parsable_certificates(loaded.certs.iter().cloned());
    let errors = loaded.errors.len();
    if std::env::var_os("HIRSEL_TRACE_TLS").as_deref() == Some(OsStr::new("1")) {
        eprintln!("hirsel-http native roots: anchors={anchors} ignored={ignored} errors={errors}");
    }
    if anchors == 0 {
        let mut reason = format!(
            "no usable TLS trust roots in SSL_CERT_FILE, SSL_CERT_DIR or the platform store \
             ({ignored} unusable certificates, {errors} load errors)"
        );
        for error in loaded.errors {
            reason.push_str(&format!("; {error}"));
        }
        return Err(reason);
    }
    let roots = RootCerts::from(
        loaded
            .certs
            .iter()
            .map(|der| Certificate::from_der(der.as_ref()).to_owned()),
    );
    let tls = TlsConfig::builder()
        .root_certs(roots)
        .unversioned_rustls_crypto_provider(hirsel_tls::public_provider())
        .build();
    Ok(Agent::config_builder().tls_config(tls).build().new_agent())
}

impl ReleaseSource {
    pub fn published() -> Self {
        Self::new(Assets::Published)
    }

    pub fn pinned_https(base: &str) -> Result<Self> {
        let uri: Uri = base.parse().map_err(|_| invalid_base())?;
        if uri.scheme_str() != Some("https")
            || uri.authority().is_none_or(|auth| {
                auth.host().is_empty()
                    || auth.as_str().contains(['@', '%'])
                    || (auth.as_str() != auth.host() && auth.port().is_none())
            })
            || uri.query().is_some()
            || base.contains('#')
            || !unambiguous_path(uri.path())
            || !uri.path().split('%').skip(1).all(|escape| {
                escape
                    .get(..2)
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                    .is_some_and(|byte| {
                        !byte.is_ascii_control()
                            && !matches!(byte, b'/' | b'\\' | b'.' | b'%' | b'?' | b'#')
                    })
            })
        {
            return Err(invalid_base());
        }
        Ok(Self::new(Assets::Https(base.trim_end_matches('/').into())))
    }

    pub fn pinned_directory(directory: &Path) -> Result<Self> {
        Ok(Self::new(Assets::Directory {
            path: directory.into(),
            pinned: OnceLock::from(open_pinned_directory(directory)?),
        }))
    }

    pub(crate) fn mirror(base: &OsStr, field: &'static str) -> Result<Self> {
        let parse = || {
            let base = base.to_str().ok_or_else(invalid_base)?;
            let Some(path) = base.strip_prefix("file://") else {
                return Self::pinned_https(base);
            };
            if !path.starts_with('/') || !unambiguous_path(path) || path.contains('%') {
                return Err(invalid_base());
            }
            // Offline, inspection and retained-generation paths need no mirror I/O.
            Ok(Self::new(Assets::Directory {
                path: PathBuf::from(path),
                pinned: OnceLock::new(),
            }))
        };
        parse().map_err(|error| Failure::input(field, format!("{field}: {}", error.detail)))
    }

    fn new(assets: Assets) -> Self {
        Self {
            assets,
            agent: Default::default(),
        }
    }

    #[cfg(test)]
    fn pinned_https_with_roots(base: &str, tls: ureq::tls::TlsConfig) -> Result<Self> {
        let source = Self::pinned_https(base)?;
        let agent = Agent::config_builder()
            .proxy(None)
            .tls_config(tls)
            .build()
            .new_agent();
        source.set_test_agent(agent);
        Ok(source)
    }

    #[cfg(test)]
    pub(crate) fn set_test_agent(&self, agent: Agent) {
        assert!(self.agent.set(Ok(agent)).is_ok());
    }

    pub(crate) fn download_to(
        &self,
        release: &Release,
        file: &mut File,
        interrupted: &mut bool,
    ) -> Result<()> {
        supported_host(&release.host)?;
        let size = release.size;
        if size == 0 || size > ArchiveLimits::default().compressed {
            return Err(Failure::integrity("invalid signed archive size"));
        }
        let asset = release.asset();
        let prefix = file
            .metadata()
            .map_err(fsx::io_failure("inspect partial archive"))?
            .len();
        let range = (0 < prefix && prefix < size).then_some((prefix, size));
        let body = self.fetch_asset(&release.tag, &asset, range)?;
        let remaining = size - body.offset;
        if body.length.is_some_and(|length| length != remaining) {
            return Err(Failure::integrity(format!(
                "{asset} length differs from signed size"
            )));
        }
        file.rewind()
            .map_err(fsx::io_failure("rewind partial archive"))?;
        let mut hash = Sha256::new();
        if body.offset == 0 {
            file.set_len(0)
                .map_err(fsx::io_failure("restart archive download"))?;
        } else {
            let hashed = io::copy(
                &mut Read::by_ref(file).take(body.offset),
                &mut crate::tree::HashWriter(&mut hash),
            )
            .map_err(fsx::io_failure("rehash partial archive"))?;
            if hashed != body.offset {
                return Err(Failure::integrity(
                    "partial archive changed during download",
                ));
            }
        }
        let digest = stream_hashed(
            body.reader,
            Some(remaining),
            remaining,
            &asset,
            file,
            hash,
            interrupted,
        )?;
        if digest != release.archive {
            return Err(Failure::integrity(format!("{asset} checksum mismatch")));
        }
        Ok(())
    }

    pub(crate) fn asset(&self, tag: &Tag, name: &str) -> Result<(Box<dyn Read>, Option<u64>)> {
        let body = self.fetch_asset(tag, name, None)?;
        Ok((body.reader, body.length))
    }

    fn fetch_asset(&self, tag: &Tag, name: &str, range: Option<(u64, u64)>) -> Result<Body> {
        let base = match &self.assets {
            Assets::Published if Class::of_tag(tag).is_rolling() => ROLLING_ASSETS,
            Assets::Published => TAGGED_ASSETS,
            Assets::Https(base) => base,
            Assets::Directory { path, pinned } => {
                let directory = if let Some(directory) = pinned.get() {
                    directory
                } else {
                    let directory = open_pinned_directory(path)?;
                    pinned.get_or_init(|| directory)
                };
                let fd = openat(
                    directory,
                    name,
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                    Mode::empty(),
                )
                .map_err(|error| {
                    if error == rustix::io::Errno::NOENT {
                        Failure::new(
                            Code::ReleaseMissing,
                            format!(
                                "local release mirror is missing {name} for {}",
                                tag.canonical()
                            ),
                        )
                    } else {
                        Failure::filesystem("open local release asset", error.into())
                    }
                })?;
                let file = File::from(fd);
                let meta = file
                    .metadata()
                    .map_err(|error| Failure::filesystem("inspect local release asset", error))?;
                if !meta.is_file() {
                    return Err(Failure::integrity(format!("{name} must be a regular file")));
                }
                return Ok(Body {
                    reader: Box::new(file),
                    length: Some(meta.len()),
                    offset: 0,
                });
            }
        };
        self.fetch(
            &format!("{base}/{}/{}", segment(&tag.canonical()), segment(name)),
            name,
            None,
            range,
        )
    }

    pub(crate) fn get(&self, url: &str, name: &str) -> Result<(Box<dyn Read>, Option<u64>)> {
        self.request(url, name, None)
    }

    /// A bearer credential is sent to `url` only and never to a redirect.
    pub(crate) fn request(
        &self,
        url: &str,
        name: &str,
        bearer: Option<&str>,
    ) -> Result<(Box<dyn Read>, Option<u64>)> {
        let body = self.fetch(url, name, bearer, None)?;
        Ok((body.reader, body.length))
    }

    fn fetch(
        &self,
        url: &str,
        name: &str,
        bearer: Option<&str>,
        range: Option<(u64, u64)>,
    ) -> Result<Body> {
        let agent = self
            .agent
            .get_or_init(release_agent)
            .as_ref()
            .map_err(|error| Failure::new(Code::InvalidInput, format!("{name}: {error}")))?;
        let mut request = agent.get(url).header("accept-encoding", "identity");
        if let Some((start, _)) = range {
            request = request.header("range", format!("bytes={start}-"));
        }
        if let Some(token) = bearer {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let mirror = matches!(self.assets, Assets::Https(_));
        let response = request
            .config()
            .https_only(true)
            .max_redirects(if mirror { 0 } else { 5 })
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::Never)
            .timeout_connect(Some(std::time::Duration::from_secs(10)))
            .timeout_per_read(Some(std::time::Duration::from_secs(60)))
            .http_status_as_error(false)
            .build()
            .call()
            .map_err(|error| request_failure(name, error))?;
        let headers = response.headers();
        let offset = match response.status().as_u16() {
            200 if !headers.contains_key("content-range") => 0,
            200 => {
                return Err(Failure::integrity(format!(
                    "{name} unexpected Content-Range"
                )));
            }
            206 => {
                let invalid = || Failure::integrity(format!("{name} invalid partial response"));
                let (start, total) = range.ok_or_else(invalid)?;
                let expected = format!("bytes {start}-{}/{total}", total - 1);
                let mut ranges = headers.get_all("content-range").iter();
                let mut lengths = headers.get_all("content-length").iter();
                if ranges.next().map(|value| value.as_bytes()) != Some(expected.as_bytes())
                    || ranges.next().is_some()
                    || lengths.next().map(|value| value.as_bytes())
                        != Some((total - start).to_string().as_bytes())
                    || lengths.next().is_some()
                    || headers.contains_key("transfer-encoding")
                    || headers.get_all("content-type").iter().any(|value| {
                        value.to_str().map_or(true, |s| {
                            s.split(';')
                                .next()
                                .unwrap_or("")
                                .trim()
                                .eq_ignore_ascii_case("multipart/byteranges")
                        })
                    })
                {
                    return Err(invalid());
                }
                start
            }
            status @ 300..=399 if mirror => {
                return Err(Failure::new(
                    Code::Unavailable,
                    format!("{name}: release mirror refused HTTP redirect {status}"),
                ));
            }
            404 => {
                return Err(Failure::new(
                    Code::ReleaseMissing,
                    if mirror {
                        format!("release mirror is missing {name} (HTTP 404)")
                    } else {
                        format!("{name} returned HTTP 404")
                    },
                ));
            }
            status => {
                return Err(Failure::new(
                    Code::Unavailable,
                    format!("{name} returned HTTP {status}"),
                ));
            }
        };
        if headers
            .get_all("content-encoding")
            .iter()
            .any(|value| !value.as_bytes().eq_ignore_ascii_case(b"identity"))
        {
            return Err(Failure::integrity(format!(
                "{name} used an unexpected content encoding"
            )));
        }
        let length = response.body().content_length();
        Ok(Body {
            reader: Box::new(response.into_body().into_reader()),
            length,
            offset,
        })
    }
}

fn invalid_base() -> Failure {
    Failure::input(
        "asset-base",
        "expected an HTTPS URL or an absolute physical file URL without userinfo, query, fragment, traversal or ambiguous separators",
    )
}

fn unambiguous_path(path: &str) -> bool {
    !path.contains(['\\', '?', '#'])
        && !path.contains("//")
        && !path.bytes().any(|byte| byte.is_ascii_control())
        && !path.split('/').any(|part| matches!(part, "." | ".."))
}

fn open_pinned_directory(path: &Path) -> Result<File> {
    let mut parts = path.components();
    let invalid = || {
        Failure::input(
            "asset-base",
            "local release directory must be absolute and physical",
        )
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    let mut directory =
        open("/", fsx::DIR, Mode::empty()).map_err(fsx::fs("open local release directory"))?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        directory = fsx::open_dir(&directory, name).map_err(|error| {
            Failure::filesystem(
                &format!(
                    "open physical release mirror directory {}",
                    crate::display_path(path)
                ),
                error.into(),
            )
        })?;
    }
    Ok(directory.into())
}

fn supported_host(target: &str) -> Result<()> {
    const HOST_ASSETS: &[&str] = &[
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "aarch64-apple-darwin",
    ];
    if HOST_ASSETS.contains(&target) {
        Ok(())
    } else {
        Err(Failure::new(
            Code::UnsupportedHost,
            format!("Hirsel does not publish a toolchain for {target}"),
        ))
    }
}

fn segment(value: &str) -> String {
    // SemVer and the fixed asset grammar contain only unreserved bytes and '+'.
    value.replace('+', "%2B")
}

fn request_failure(name: &str, error: ureq::Error) -> Failure {
    use ureq::Error;
    let reason = match error {
        Error::RequireHttpsOnly(_) => "refused a redirect outside HTTPS",
        Error::TooManyRedirects => "exceeded five redirects",
        Error::RedirectFailed => "could not follow redirect",
        Error::Rustls(_) | Error::Tls(_) => "TLS verification or handshake failed",
        Error::Io(error)
            if error
                .get_ref()
                .is_some_and(|inner| inner.is::<rustls::Error>()) =>
        {
            "TLS verification or handshake failed"
        }
        Error::Timeout(_) => "request timed out",
        Error::HostNotFound => "could not resolve release host",
        _ => "release request failed",
    };
    Failure::new(Code::Unavailable, format!("{name}: {reason}"))
}

pub(crate) fn metadata(
    body: Box<dyn Read>,
    length: Option<u64>,
    limit: u64,
    name: &str,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream(body, length, limit, name, &mut bytes)?;
    Ok(bytes)
}

pub(crate) fn stream(
    body: impl Read,
    length: Option<u64>,
    limit: u64,
    name: &str,
    output: impl Write,
) -> Result<Digest> {
    stream_hashed(body, length, limit, name, output, Sha256::new(), &mut false)
}

fn stream_hashed(
    mut body: impl Read,
    length: Option<u64>,
    limit: u64,
    name: &str,
    mut output: impl Write,
    mut hash: Sha256,
    interrupted: &mut bool,
) -> Result<Digest> {
    let over_limit = || Failure::integrity(format!("{name} exceeds {limit} bytes"));
    if length.is_some_and(|length| length > limit) {
        return Err(over_limit());
    }
    let mut count = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = body.read(&mut buffer).map_err(|error| {
            *interrupted = error.kind() != io::ErrorKind::InvalidData;
            match error.kind() {
                io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => {
                    Failure::integrity(format!("{name} has a truncated or invalid body"))
                }
                io::ErrorKind::Interrupted => {
                    Failure::new(Code::Interrupted, format!("{name} transfer interrupted"))
                }
                _ => Failure::new(Code::Unavailable, format!("{name} transfer failed")),
            }
        })?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > limit {
            return Err(over_limit());
        }
        hash.update(&buffer[..n]);
        output
            .write_all(&buffer[..n])
            .map_err(|error| Failure::filesystem("write archive download", error))?;
    }
    if length.is_some_and(|length| count != length) {
        *interrupted = true;
        return Err(Failure::integrity(format!("{name} has a truncated body")));
    }
    Ok(Digest::finish(hash))
}

#[cfg(test)]
#[path = "transport_tests.rs"]
pub(crate) mod tests;
