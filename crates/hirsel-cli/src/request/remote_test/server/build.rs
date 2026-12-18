use super::signing::bind_credential_auth;
use crate::request::remote_test::Error;
use hirsel_config_schema::user_v1::Remote as Config;
use hirsel_core_driver::host::HOST_TARGET;
use hirsel_core_driver::remote;
use hirsel_core_ids::CompilerIdentity;
use hirsel_pkg::package_store::Transport;
use std::fs::{self, File};
use std::io;
use std::path::Path;

pub(in crate::request::remote_test) use crate::request::remote_build_worker::{
    CONTENT_TYPE, DIAGNOSTIC_BYTES, ROUTE,
};
pub(in crate::request::remote_test) use hirsel_core_driver::remote::build::{
    REQUEST as REQUEST_BYTES, RESULT as RESULT_BYTES,
};
pub(in crate::request::remote_test) const RESULT: &str = "result";
pub(in crate::request::remote_test) const DIAGNOSTIC: &str = "diagnostic";
const CONFIG: &str = "builder.hcfg";
const KEY: &str = "builder_key";
const DEPOT_TOKEN: &str = "builder-depot-token";

pub(super) struct Builder {
    compiler: CompilerIdentity,
    config: Config,
    pub(super) key: String,
}

/// The identity a build request names in its headers, checked before the
/// supervisor reserves custody or reads the body.
pub(super) struct Claim<'a> {
    pub compiler: Option<&'a str>,
    pub target: Option<&'a str>,
    pub builder: Option<&'a str>,
}

pub(super) fn bounded(mut text: String) -> Vec<u8> {
    if text.len() > DIAGNOSTIC_BYTES {
        let mut end = DIAGNOSTIC_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text.into_bytes()
}

impl Builder {
    pub(super) fn open(
        compiler: CompilerIdentity,
        credentials: &Path,
    ) -> Result<Option<Self>, Error> {
        let path = credentials.join(CONFIG);
        if !path.try_exists()? {
            return Ok(None);
        }
        if credentials.join("verdict.hcfg").try_exists()? {
            return Err("a runner holds either verdict.hcfg or builder.hcfg, not both".into());
        }
        let config = hirsel_config_schema::user_config::decode(File::open(&path)?)?
            .cache
            .ok_or("builder.hcfg requires a builder Depot configuration")?;
        let builder = Self::bind(compiler, config, credentials)?;
        remote::for_request(
            &Transport::online(),
            Some(builder.config.clone()),
            Default::default(),
            compiler,
            Some(Path::new("/var/lib/hirsel-runner")),
        )?
        .ok_or("builder Depot unavailable")?;
        Ok(Some(builder))
    }

    fn bind(
        compiler: CompilerIdentity,
        mut config: Config,
        credentials: &Path,
    ) -> Result<Self, Error> {
        if config.namespace.is_some() || config.signing_key.is_some() || config.trusted.len() != 1 {
            return Err(
                "builder.hcfg requires one trusted builder, no namespace and no signing_key".into(),
            );
        }
        bind_credential_auth(&mut config.read_auth, credentials, DEPOT_TOKEN)?;
        bind_credential_auth(&mut config.write_auth, credentials, DEPOT_TOKEN)?;
        let path = credentials.join(KEY);
        let public = hirsel_core_net::key_wrap::ed25519_public(&fs::read(&path)?)
            .map_err(|_| "invalid runner builder key")?;
        let key = hirsel_core_ids::hex::encode(&public);
        if !config
            .trusted
            .iter()
            .any(|trusted| trusted.eq_ignore_ascii_case(&key))
        {
            return Err("runner builder_key must belong to cache.trusted in builder.hcfg".into());
        }
        config.signing_key = Some(path.to_str().ok_or("invalid credential path")?.to_owned());
        Ok(Self {
            compiler,
            config,
            key,
        })
    }

    /// 400 for a missing or malformed identity, 412 naming the first
    /// identity this runner cannot serve.
    pub(super) fn admit(&self, claim: &Claim<'_>) -> Result<(), (u16, &'static [u8])> {
        let compiler = claim.compiler.filter(|v| super::hex(v, 64));
        let builder = claim.builder.filter(|v| super::hex(v, 64));
        let target = claim.target.filter(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        });
        let (Some(compiler), Some(target), Some(builder)) = (compiler, target, builder) else {
            return Err((400, b"".as_slice()));
        };
        if compiler != self.compiler.0.to_string() {
            return Err((412, b"compiler".as_slice()));
        }
        if target != HOST_TARGET.triple() {
            return Err((412, b"target".as_slice()));
        }
        if builder != self.key {
            return Err((412, b"builder".as_slice()));
        }
        Ok(())
    }

    pub(super) fn validate(&self, request: &[u8]) -> io::Result<()> {
        remote::build::validate(self.compiler, request)
    }

    /// Publish one completed attempt through a fresh session, so the
    /// catalog it updates is never one an earlier attempt cached.
    pub(super) fn publish(&self, request: &[u8], result: &[u8]) -> io::Result<()> {
        let scratch = tempfile::Builder::new()
            .prefix("publish-")
            .tempdir_in("/run/hirsel-runner")?;
        let remote = remote::for_request(
            &Transport::online(),
            Some(self.config.clone()),
            Default::default(),
            self.compiler,
            Some(scratch.path()),
        )
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("builder Depot unavailable"))?;
        remote::build::publish(&remote, request, result)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) fn builder(trusted: &str) -> Result<Builder, Error> {
        let credentials = tempfile::tempdir().unwrap();
        let key = hirsel_core_net::key_wrap::ed25519_generate();
        fs::write(credentials.path().join(KEY), &key).unwrap();
        let public =
            hirsel_core_ids::hex::encode(&hirsel_core_net::key_wrap::ed25519_public(&key).unwrap());
        let trusted = if trusted.is_empty() {
            public
        } else {
            trusted.to_owned()
        };
        let config = hirsel_config_schema::user_config::decode(
            format!(r#"user_v1.Config(routes: [], cache: Some(Remote(url: "https://depot.example", namespace: None, trusted: [{trusted:?}], trusted_checkers: [], trusted_testers: [], verdict_epochs: [], signing_key: None, read_auth: Some(Bearer(File("builder-depot-token"))), write_auth: Some(Bearer(File("builder-depot-token"))), settings: None)))"#).as_bytes(),
        )
        .unwrap()
        .cache
        .unwrap();
        Builder::bind(
            CompilerIdentity::new(hirsel_core_ids::ContentHash::of_bytes(b"runner compiler")),
            config,
            credentials.path(),
        )
    }

    #[test]
    fn build_headers_name_this_runners_compiler_target_and_builder_key() {
        let builder = builder("").unwrap();
        let compiler = builder.compiler.0.to_string();
        let key = builder.key.clone();
        let uppercase = compiler.to_uppercase();
        let claim = |compiler, target, builder| Claim {
            compiler: Some(compiler),
            target: Some(target),
            builder: Some(builder),
        };
        let host = HOST_TARGET.triple();
        builder.admit(&claim(&compiler, host, &key)).unwrap();
        let other = "0".repeat(64);
        assert_eq!(
            builder.admit(&claim(&other, host, &key)),
            Err((412, &b"compiler"[..]))
        );
        for target in hirsel_core_layout::Target::ALL {
            if target.triple() != host {
                assert_eq!(
                    builder.admit(&claim(&compiler, target.triple(), &key)),
                    Err((412, &b"target"[..]))
                );
            }
        }
        assert_eq!(
            builder.admit(&claim(&compiler, host, &other)),
            Err((412, &b"builder"[..]))
        );
        assert_eq!(
            builder.admit(&claim(&uppercase, host, &key)),
            Err((400, &b""[..]))
        );
        assert_eq!(
            builder.admit(&claim(&compiler, host, &key.to_uppercase())),
            Err((400, &b""[..]))
        );
        assert_eq!(
            builder.admit(&Claim {
                compiler: Some(&compiler),
                target: None,
                builder: Some(&key),
            }),
            Err((400, &b""[..]))
        );
    }

    #[test]
    fn builder_key_must_be_a_trusted_builder() {
        let error = builder(&"5a".repeat(32)).err().unwrap();
        assert!(error.to_string().contains("cache.trusted"), "{error}");
    }
}
