use std::path::Path;

pub(in crate::remote) fn http_uri(url: &str) -> Result<ureq::http::Uri, String> {
    let uri = url
        .parse::<ureq::http::Uri>()
        .map_err(|_| "invalid depot URL")?;
    if !matches!(uri.scheme_str(), Some("http" | "https"))
        || uri.host().is_none_or(str::is_empty)
        || uri
            .authority()
            .is_some_and(|authority| authority.as_str().contains('@'))
        || uri.query().is_some()
    {
        return Err("depot URL requires HTTP(S) or file:///absolute/path and cannot contain credentials or a query".into());
    }
    Ok(uri)
}

pub(in crate::remote) fn directory(url: &str) -> Option<&Path> {
    let path = Path::new(url.strip_prefix("file://")?);
    (path.is_absolute() && path.file_name().is_some()).then_some(path)
}

pub(super) fn bearer(
    auth: Option<&hirsel_config_schema::user_v1::DepotAuth>,
) -> Result<Option<ureq::http::HeaderValue>, String> {
    use hirsel_config_schema::user_v1::{Binding, DepotAuth};
    let Some(DepotAuth::Bearer(source)) = auth else {
        return Ok(None);
    };
    let token = match source {
        Binding::Environment(name) => {
            if name.is_empty() || name.contains(['=', '\0']) {
                return Err("invalid depot token environment name".into());
            }
            std::env::var(name).map_err(|_| "depot token environment variable unavailable")?
        }
        Binding::Sealed(_) => {
            return Err("sealed depot tokens are not supported; use env or file binding".into());
        }
        Binding::File(path) => {
            std::fs::read_to_string(path).map_err(|_| "depot token file unavailable")?
        }
    };
    let token = token
        .strip_suffix("\r\n")
        .or_else(|| token.strip_suffix('\n'))
        .unwrap_or(&token);
    let value = token.trim_end_matches('=');
    if value.is_empty()
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/".contains(&b))
    {
        return Err("invalid depot Bearer token".into());
    }
    let mut header = ureq::http::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| "invalid depot Bearer token")?;
    header.set_sensitive(true);
    Ok(Some(header))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteFailureKind {
    Transport,
    ProxyOrAuth,
    HttpStatus,
    CircuitOpen,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct RemoteStatus {
    pub reached: bool,
    pub requests: u64,
    pub failures: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<RemoteFailureKind>,
}

impl RemoteStatus {
    pub fn unavailable(&self) -> bool {
        self.failures > 0 && !self.reached
    }

    pub fn warning(&self) -> Option<String> {
        if !self.unavailable() {
            return None;
        }
        let detail = match (self.failure_kind, self.last_http_status) {
            (Some(RemoteFailureKind::ProxyOrAuth), Some(code)) => format!("HTTP {code}"),
            (Some(RemoteFailureKind::ProxyOrAuth), None) => "proxy or auth refusal".into(),
            (Some(RemoteFailureKind::HttpStatus), Some(code)) => format!("HTTP {code}"),
            (Some(RemoteFailureKind::CircuitOpen), _) => "circuit open after prior failure".into(),
            _ => "transport error".into(),
        };
        let noun = if self.failures == 1 {
            "request"
        } else {
            "requests"
        };
        Some(format!(
            "remote cache unavailable ({detail}; {} failed {noun}); continuing locally",
            self.failures
        ))
    }

    pub(super) fn record_reached(&mut self) {
        self.requests += 1;
        self.reached = true;
    }

    pub(super) fn record_failure(
        &mut self,
        kind: RemoteFailureKind,
        http_status: Option<u16>,
        count_request: bool,
    ) {
        if count_request {
            self.requests += 1;
        }
        self.failures += 1;
        if let Some(code) = http_status {
            self.last_http_status = Some(code);
        }
        if self.failure_kind.is_none() || kind != RemoteFailureKind::CircuitOpen {
            self.failure_kind = Some(kind);
        }
    }

    pub(super) fn record_http_read<B>(
        &mut self,
        status: u16,
        response: &Result<ureq::http::Response<B>, ureq::Error>,
        ok_codes: &[u16],
    ) {
        if ok_codes.contains(&status) {
            self.record_reached();
        } else if status == 0 {
            let kind = match response.as_ref().err() {
                Some(ureq::Error::ConnectProxyFailed(_)) => RemoteFailureKind::ProxyOrAuth,
                _ => RemoteFailureKind::Transport,
            };
            self.record_failure(kind, None, true);
        } else if matches!(status, 401 | 403 | 407) {
            self.record_failure(RemoteFailureKind::ProxyOrAuth, Some(status), true);
        } else {
            self.record_failure(RemoteFailureKind::HttpStatus, Some(status), true);
        }
    }
}
