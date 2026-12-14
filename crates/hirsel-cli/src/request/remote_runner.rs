use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(super) type Error = Box<dyn std::error::Error>;

pub(super) const CUSTODY_REMAINING_MS: &str = "Hirsel-Custody-Remaining-Ms";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(2);
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(1800);
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub(super) enum Failure {
    Unavailable(String),
    Interrupted,
    Invalid(Error),
}
impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Invalid(error)
    }
}
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Invalid(error.into())
    }
}

/// The bearer token in `variable`: printable ASCII, at most 4 KiB. It is
/// sent only in the Authorization header of requests to the runner origin.
pub(super) fn token(variable: &str) -> Result<String, Error> {
    std::env::var(variable)
        .ok()
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 4096
                && value.bytes().all(|byte| byte.is_ascii_graphic())
        })
        .ok_or_else(|| format!("set {variable} to the runner bearer token").into())
}

pub(super) struct Runner {
    base: String,
    authorization: String,
    label: &'static str,
    pub(super) agent: ureq::Agent,
    cancel_agent: ureq::Agent,
}

impl Runner {
    pub(super) fn new(
        origin: &str,
        route: &str,
        token: String,
        label: &'static str,
    ) -> Result<Self, Error> {
        let uri: ureq::http::Uri = origin.parse()?;
        if uri.scheme_str() != Some("https")
            || uri.host().is_none()
            || uri.query().is_some()
            || !matches!(uri.path(), "" | "/")
            || origin.contains(['@', '#'])
        {
            return Err("--remote requires an HTTPS origin without a path or credentials".into());
        }
        let profile = hirsel_tls::OwnedKex::provisioned()?;
        Ok(Self {
            base: format!("{}{route}", origin.trim_end_matches('/')),
            authorization: format!("Bearer {token}"),
            label,
            agent: hirsel_http::remote_test_agent(REQUEST_TIMEOUT, profile)?,
            cancel_agent: hirsel_http::remote_test_agent(CANCEL_TIMEOUT, profile)?,
        })
    }

    pub(super) fn authorization(&self) -> &str {
        &self.authorization
    }

    /// A fresh attempt under a random 128-bit ID. Dropping it cancels the
    /// attempt on the runner.
    pub(super) fn attempt(&self) -> Result<Attempt<'_>, Failure> {
        let mut nonce = [0; 16];
        use ring::rand::{SecureRandom, SystemRandom};
        SystemRandom::new().fill(&mut nonce).map_err(|_| {
            Failure::Invalid(format!("could not generate a {} attempt ID", self.label).into())
        })?;
        let id = nonce
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Ok(Attempt {
            runner: self,
            url: format!("{}/{id}", self.base),
        })
    }

    pub(super) fn http(&self, status: u16) -> Failure {
        match status {
            429 | 502..=504 => Failure::Unavailable(format!("HTTP {status}")),
            _ => Failure::Invalid(format!("{} runner replied HTTP {status}", self.label).into()),
        }
    }
}

pub(super) struct Attempt<'a> {
    runner: &'a Runner,
    url: String,
}
impl Attempt<'_> {
    pub(super) fn url(&self) -> &str {
        &self.url
    }
}
impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        // The authenticated runner reaps the attempt even when the response is lost.
        let _ = self
            .runner
            .cancel_agent
            .delete(&self.url)
            .header("Authorization", &self.runner.authorization)
            .call();
    }
}

pub(super) fn network(error: ureq::Error) -> Failure {
    if INTERRUPTED.load(Ordering::Relaxed) {
        return Failure::Interrupted;
    }
    Failure::Unavailable(error.to_string())
}

pub(super) fn custody_deadline(
    headers: &ureq::http::HeaderMap,
    received: Instant,
) -> Result<Instant, Failure> {
    let invalid = || Failure::Invalid("invalid Hirsel-Custody-Remaining-Ms response header".into());
    let mut values = headers.get_all(CUSTODY_REMAINING_MS).iter();
    let timeout = match values.next() {
        None => ATTEMPT_TIMEOUT,
        Some(value) => {
            let value = value.to_str().map_err(|_| invalid())?;
            if values.next().is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            let ms: u64 = value.parse().map_err(|_| invalid())?;
            if ms == 0 {
                return Err(invalid());
            }
            Duration::from_millis(ms)
        }
    };
    received.checked_add(timeout).ok_or_else(invalid)
}

/// The timeout for one request made before `deadline`.
pub(super) fn request_timeout(deadline: Instant) -> Result<Duration, Failure> {
    Ok(REQUEST_TIMEOUT.min(remaining(deadline)?))
}

pub(super) fn poll_pause(deadline: Instant) -> Result<(), Failure> {
    std::thread::sleep(Duration::from_millis(200).min(remaining(deadline)?));
    Ok(())
}

pub(super) fn remaining(deadline: Instant) -> Result<Duration, Failure> {
    if INTERRUPTED.load(Ordering::Relaxed) {
        return Err(Failure::Interrupted);
    }
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or_else(|| Failure::Unavailable("attempt deadline expired".into()))
}

pub(super) fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::Relaxed)
}

#[test]
fn runner_profile_custody_header_accepts_long_budgets_and_rejects_bad_values() {
    let mut headers = ureq::http::HeaderMap::new();
    let name = ureq::http::HeaderName::from_static("hirsel-custody-remaining-ms");
    let received = Instant::now();
    assert_eq!(
        custody_deadline(&headers, received).unwrap() - received,
        Duration::from_secs(1800)
    );
    headers.insert(&name, "3600000".parse().unwrap());
    assert_eq!(
        custody_deadline(&headers, received).unwrap() - received,
        Duration::from_secs(3600)
    );
    headers.append(&name, "3600000".parse().unwrap());
    assert!(matches!(
        custody_deadline(&headers, received),
        Err(Failure::Invalid(_))
    ));
    for bad in ["0", "", "-1", "+1", "3, 5", "18446744073709551616"] {
        headers.insert(&name, bad.parse().unwrap());
        assert!(
            matches!(
                custody_deadline(&headers, received),
                Err(Failure::Invalid(_))
            ),
            "{bad:?}"
        );
    }
}

extern "C" fn interrupt(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::Relaxed);
}

/// SIGINT marks the attempt interrupted instead of ending the process, so
/// the attempt is cancelled on the way out. Dropping restores the handler.
pub(super) struct Signals(libc::sighandler_t);
impl Signals {
    pub(super) fn install() -> io::Result<Self> {
        INTERRUPTED.store(false, Ordering::Relaxed);
        // SAFETY: the handler only stores to a lock-free atomic.
        let previous =
            unsafe { libc::signal(libc::SIGINT, interrupt as *const () as libc::sighandler_t) };
        if previous == libc::SIG_ERR {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(previous))
        }
    }
}
impl Drop for Signals {
    fn drop(&mut self) {
        // SAFETY: restore the handler returned by signal at installation.
        unsafe { libc::signal(libc::SIGINT, self.0) };
    }
}
