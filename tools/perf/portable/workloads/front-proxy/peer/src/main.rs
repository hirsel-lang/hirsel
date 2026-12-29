use arc_swap::ArcSwap;
use async_trait::async_trait;
use bytes::Bytes;
use pingora_core::{
    listeners::tls::TlsSettings,
    server::{configuration::ServerConf, Server},
    upstreams::peer::HttpPeer,
    Result,
};
use pingora_http::{RequestHeader, ResponseHeader};
use pingora_proxy::{ProxyHttp, Session};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    os::unix::net::UnixListener,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct Policy {
    generation: Bytes,
    files: HashMap<String, Bytes>,
}
impl Policy {
    fn load() -> std::io::Result<Self> {
        let generation = fs::read("generation")?;
        assert!(generation == b"a" || generation == b"b");
        let mut files = HashMap::new();
        for path in ["4096.txt", "65536.txt", "65536.txt.gz", "1048576.txt"] {
            files.insert(
                format!("/static/{path}"),
                Bytes::from(fs::read(format!("static/{path}"))?),
            );
        }
        Ok(Self {
            generation: generation.into(),
            files,
        })
    }
}
struct App {
    policy: Arc<ArcSwap<Policy>>,
    buckets: Mutex<HashMap<(String, bool), Instant>>,
}
impl App {
    fn admit(&self, ip: &str, slow: bool) -> bool {
        let now = Instant::now();
        let mut map = self.buckets.lock().unwrap();
        let next = map.entry((ip.to_owned(), slow)).or_insert(now);
        if *next
            > now
                + if slow {
                    Duration::from_secs(10)
                } else {
                    Duration::from_micros(255)
                }
        {
            return false;
        }
        *next = now.max(*next)
            + if slow {
                Duration::from_secs(10)
            } else {
                Duration::from_micros(1)
            };
        true
    }
}
#[async_trait]
impl ProxyHttp for App {
    type CTX = ();
    fn new_ctx(&self) {}
    async fn upstream_peer(&self, _: &mut Session, _: &mut ()) -> Result<Box<HttpPeer>> {
        Ok(Box::new(HttpPeer::new(
            "127.0.0.1:19442",
            false,
            String::new(),
        )))
    }
    async fn upstream_request_filter(
        &self,
        _: &mut Session,
        req: &mut RequestHeader,
        _: &mut (),
    ) -> Result<()> {
        req.remove_header("x-discard");
        req.insert_header("Host", "upstream.test")?;
        Ok(())
    }
    async fn request_filter(&self, s: &mut Session, _: &mut ()) -> Result<bool> {
        let req = s.req_header();
        let path = req.uri.path();
        let get = |key: &str| {
            req.headers
                .get(key)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
        };
        let state = self.policy.load_full();
        let mut code = 200;
        let mut tag = None;
        let mut content_range = None;
        let mut gzip = false;
        let body = if path == "/generation" {
            state.generation.clone()
        } else if let Some(identity) = state.files.get(path) {
            let gz = state
                .files
                .get(&format!("{path}.gz"))
                .filter(|_| get("accept-encoding") == "gzip");
            gzip = gz.is_some();
            let b = gz.unwrap_or(identity);
            let validator = format!(
                "\"{}-{}-{}\"",
                path.trim_start_matches("/static/"),
                b.len(),
                gzip
            );
            let unchanged = get("if-none-match") == validator;
            tag = Some(validator);
            if unchanged {
                code = 304;
                Bytes::new()
            } else if let Some((lo, hi)) = get("range")
                .strip_prefix("bytes=")
                .and_then(|r| r.split_once('-'))
                .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
                .filter(|(a, z)| a <= z && *z < b.len())
            {
                code = 206;
                content_range = Some(format!("bytes {lo}-{hi}/{}", b.len()));
                b.slice(lo..=hi)
            } else {
                b.clone()
            }
        } else if (path == "/rate" || path == "/limit")
            && !self.admit(get("cf-connecting-ip"), path == "/limit")
        {
            code = 429;
            Bytes::new()
        } else {
            return Ok(false);
        };
        let mut head = ResponseHeader::build(code, None)?;
        if let Some(v) = tag {
            head.insert_header("ETag", v)?;
        }
        if let Some(v) = content_range {
            head.insert_header("Content-Range", v)?;
        }
        if gzip {
            head.insert_header("Content-Encoding", "gzip")?;
        }
        if code != 304 {
            head.insert_header("Content-Type", "text/plain")?;
            head.insert_header("Content-Length", body.len().to_string())?;
        }
        s.write_response_header(Box::new(head), body.is_empty())
            .await?;
        if !body.is_empty() {
            s.write_response_body(Some(body), true).await?;
        }
        Ok(true)
    }
}
fn main() {
    let conf = ServerConf {
        threads: 1,
        upstream_keepalive_pool_size: 32,
        grace_period_seconds: Some(0),
        ..Default::default()
    };
    let mut server = Server::new_with_opt_and_conf(None, conf);
    server.bootstrap();
    let policy = Arc::new(ArcSwap::from_pointee(Policy::load().unwrap()));
    let updated = policy.clone();
    let control = UnixListener::bind("pingora.sock").unwrap();
    std::thread::spawn(move || {
        for incoming in control.incoming() {
            if let (Ok(mut conn), Ok(next)) = (incoming, Policy::load()) {
                updated.store(Arc::new(next));
                let _ = conn.write_all(b"ok\n");
            }
        }
    });
    let mut svc = pingora_proxy::http_proxy_service(
        &server.configuration,
        App {
            policy,
            buckets: Mutex::default(),
        },
    );
    svc.add_uds("origin.sock", None);
    let mut tls = TlsSettings::intermediate("leaf.pem", "leaf.key").unwrap();
    tls.set_ciphersuites("TLS_AES_128_GCM_SHA256").unwrap();
    svc.add_tls_with_settings("127.0.0.1:19443", None, tls);
    server.add_service(svc);
    server.run_forever();
}
