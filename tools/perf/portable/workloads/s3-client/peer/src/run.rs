use crate::{ACCESS_KEY, BUCKET, PART, REGION, SECRET_KEY, SPAN, Target, pattern, window};
use bytes::Bytes;
use futures_util::future::join_all;
use std::io::{Read, Write};
use std::time::Instant;

#[allow(async_fn_in_trait)]
pub trait Client {
    type Upload;
    type Part;
    fn new(t: &Target) -> Self;
    fn sign(&self, key: &str) -> Vec<(String, String)>;
    async fn get(&self, key: &str) -> Bytes;
    async fn range(&self, key: &str, lo: u64, hi: u64) -> Bytes;
    async fn put(&self, key: &str, body: Bytes);
    async fn list(&self, prefix: &str, each: impl FnMut(&str, u64));
    async fn create(&self, key: &str) -> Self::Upload;
    async fn part(&self, key: &str, upload: &Self::Upload, n: usize, body: Bytes) -> Self::Part;
    async fn complete(&self, key: &str, upload: Self::Upload, parts: Vec<Self::Part>);
    async fn abort(&self, key: &str, upload: Self::Upload);
    async fn delete(&self, key: &str);
}

/// Asks perf to start or stop counting and waits until it has.
fn toggle(dir: Option<&str>, command: &str) {
    let Some(dir) = dir else { return };
    let mut ctl = std::fs::OpenOptions::new().write(true).open(format!("{dir}/perf.ctl")).unwrap();
    ctl.write_all(command.as_bytes()).unwrap();
    let mut ack = [0u8; 5];
    std::fs::File::open(format!("{dir}/perf.ack")).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

struct Row<'a, C: Client> {
    client: &'a C,
    kind: &'a str,
    size: usize,
    objects: Bytes,
    bodies: Vec<Bytes>,
}

impl<C: Client> Row<'_, C> {
    fn expect(&self, i: usize, got: &[u8], whole: bool) {
        let want = &self.objects[window(self.size, i)];
        assert_eq!(got.len(), want.len());
        if whole {
            assert!(got == want, "the body of object {i} differs");
        } else {
            assert_eq!(got[got.len() - 8..], want[want.len() - 8..]);
        }
    }

    /// One operation, and what it adds to the row's digest.
    async fn once(&self, i: usize, whole: bool) -> u64 {
        let (c, size, slot) = (self.client, self.size, i % 8);
        match self.kind {
            "sign" => {
                let signed = c.sign(&format!("get/{size}/{slot}"));
                signed.iter().map(|(k, v)| (k.len() + v.len()) as u64).sum::<u64>().min(1)
            }
            "list" => {
                let mut sum = 0;
                c.list("list", |key, size| sum += size + key.len() as u64).await;
                sum
            }
            "create" => {
                c.create(&format!("made/{slot}")).await;
                1
            }
            "get" | "new" => {
                let got = c.get(&format!("{}/{size}/{slot}", self.kind)).await;
                self.expect(slot, &got, whole);
                got.len() as u64
            }
            "put" => {
                c.put(&format!("put/{size}/{slot}"), self.bodies[slot].clone()).await;
                size as u64
            }
            "ranges" => {
                let key = format!("get/{size}/{slot}");
                let want = &self.objects[window(size, slot)];
                let step = size / 16;
                let got = join_all((0..16).map(|k| {
                    let lo = (k * step) as u64;
                    c.range(&key, lo, lo + SPAN as u64)
                }))
                .await;
                for (k, got) in got.iter().enumerate() {
                    let want = &want[k * step..k * step + SPAN];
                    assert_eq!(got.len(), SPAN);
                    assert_eq!(got[SPAN - 8..], want[SPAN - 8..]);
                    assert!(!whole || got == want, "range {k} differs");
                }
                (got.len() * SPAN) as u64
            }
            "upload" => {
                let key = format!("up/{size}/{slot}");
                let id = c.create(&key).await;
                let bodies = self.bodies.iter().cloned().enumerate();
                let parts = join_all(bodies.map(|(n, body)| c.part(&key, &id, n, body))).await;
                c.complete(&key, id, parts).await;
                8 * PART as u64
            }
            other => panic!("unknown row {other}"),
        }
    }
}

async fn measure<C: Client>(args: &[String], count: impl Fn() -> u64) {
    let [kind, size, ops, port, ca, rest @ ..] = args else {
        panic!("give ROW SIZE OPS PORT CA [DIR]");
    };
    let (size, ops): (usize, usize) = (size.parse().unwrap(), ops.parse().unwrap());
    let tls = ca != "-";
    let client = C::new(&Target {
        endpoint: format!("{}://127.0.0.1:{port}", if tls { "https" } else { "http" }),
        region: REGION.into(),
        bucket: BUCKET.into(),
        access_key: ACCESS_KEY.into(),
        secret_key: SECRET_KEY.into(),
        ca: tls.then(|| std::fs::read(ca).unwrap()),
    });
    let dir = rest.first().map(String::as_str);
    let objects = pattern(size);
    let sends = kind == "put" || kind == "upload";
    let bodies = (0..if sends { 8 } else { 0 })
        .map(|i| Bytes::copy_from_slice(&objects[window(size, i)]))
        .collect();
    let row = Row { client: &client, kind, size, objects, bodies };
    let warm = if size > SPAN || kind == "list" { 8 } else { 200 };
    for i in 0..warm {
        row.once(i, true).await;
    }
    if kind != "sign" {
        client.get("stats").await;
    }
    let before = count();
    toggle(dir, "enable\n");
    let start = Instant::now();
    let mut digest = 0;
    for i in 0..ops {
        digest += row.once(i, false).await;
    }
    let kernel_ns = start.elapsed().as_nanos();
    toggle(dir, "disable\n");
    let allocations = count() - before;
    let server = if kind == "sign" {
        let signed: Vec<String> =
            client.sign("get/4096/0").iter().map(|(k, v)| format!("\"{k}\":\"{v}\"")).collect();
        format!("{{{}}}", signed.join(","))
    } else {
        String::from_utf8(client.get("stats").await.to_vec()).unwrap()
    };
    for i in 0..8 {
        row.once(i, true).await;
    }
    println!(
        "{{\"units\":{ops},\"kernel_ns\":{kernel_ns},\"digest\":{digest},\
         \"allocations\":{allocations},\"server\":{server}}}"
    );
}

pub fn main(count: impl Fn() -> u64) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        match args[0].as_str() {
            "object_store" => measure::<crate::native::Client>(&args[1..], count).await,
            "aws-sdk" => measure::<crate::sdk::Client>(&args[1..], count).await,
            other => panic!("unknown client {other}"),
        }
    });
}
