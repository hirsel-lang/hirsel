use std::fs;
use std::path::Path;

pub const SEED: u64 = 0x4854_4f4d;
pub const COLD_COUNT: usize = 64;
pub const WARM_COUNT: usize = 1024;
pub const WARM_QUERIES_PER_DOC: usize = 4;
pub const NEG_FILE_COUNT: usize = 48;
pub const NEG_PATH_COUNT: usize = 12;
pub const NEG_MISSING_COUNT: usize = 4;
pub const LAUNCHES: usize = 501;

pub const COLD_QUERIES: [&str; 12] = [
    "package.name",
    "package.revision",
    "package.published",
    "package.created",
    "package.endpoint.host",
    "package.endpoint",
    "package.tags.1",
    "service.retry.backoff.base_ms",
    "routes.1.path",
    "workers",
    "service.retry",
    "package.release_date",
];

pub const WARM_QUERY_PATTERNS: [&str; 8] = [
    "package.name",
    "service.retry.backoff.base_ms",
    "package.endpoint.host",
    "routes.2.path",
    "package.created",
    "workers.1.queue",
    "dependencies.http.version",
    "service.retry",
];

pub const NEG_MISSING_PATHS: [&str; NEG_PATH_COUNT] = [
    "package.nonexistent",
    "missing_table.key",
    "routes.99.path",
    "workers.99.name",
    "package.tags.99",
    "package.tags.not_an_index",
    "package.name.child",
    "package.revision.sub",
    "service.retry.backoff.missing",
    "package.endpoint.unknown_field",
    "package..name",
    "routes.0.missing_leaf",
];

pub const NEG_MISSING_FILES: [&str; NEG_MISSING_COUNT] = [
    "inputs/does-not-exist-0.toml",
    "inputs/does-not-exist-1.toml",
    "inputs/does-not-exist-2.toml",
    "inputs/does-not-exist-3.toml",
];

#[derive(Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn range(&mut self, upper: usize) -> usize {
        (self.next_u64() % (upper as u64)) as usize
    }

    pub fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[self.range(items.len())]
    }
}

pub fn cold_path(i: usize) -> String {
    format!("inputs/cold-{i:02}.toml")
}

pub fn warm_path(i: usize) -> String {
    format!("inputs/warm-{i:04}.toml")
}

pub fn neg_path(i: usize) -> String {
    format!("inputs/neg-{i:02}.toml")
}

fn build_manifest(rng: &mut SplitMix64, idx: usize, extra_routes: usize, extra_workers: usize, extra_deps: usize) -> String {
    let regions = ["us-east", "us-west", "eu-central", "eu-west", "ap-south", "ap-northeast"];
    let envs = ["prod", "staging", "canary", "edge", "batch"];
    let methods = ["GET", "POST", "PUT", "DELETE", "PATCH"];
    let queues = ["ingest", "index", "notify", "billing", "audit", "compact"];
    let owners = ["platform", "storage", "edge-net", "runtime", "search", "control"];
    let features = ["tls", "metrics", "compression", "http2", "tracing", "json", "simd", "cache"];

    let year = 2024 + rng.range(3);
    let month = 1 + rng.range(12);
    let day = 1 + rng.range(28);
    let hour = rng.range(24);
    let minute = rng.range(60);
    let second = rng.range(60);

    let region = rng.pick(&regions);
    let env_name = rng.pick(&envs);
    let owner = rng.pick(&owners);
    let port = 8000 + rng.range(2000);
    let rev = 100 + rng.range(90000);
    let published = (rng.next_u64() & 1) == 0;
    let weight_tenths = 5 + rng.range(90);
    let weight = format!("{}.{}", weight_tenths / 10, weight_tenths % 10);
    let octet_c = 1 + rng.range(240);
    let octet_d = 1 + rng.range(240);
    let base_ms = 10 + rng.range(250);
    let max_attempts = 2 + rng.range(8);
    let max_conns = 64 + rng.range(4096);
    let sample_rate = format!("0.{}", 1 + rng.range(9));
    let f0 = rng.pick(&features);
    let f1 = rng.pick(&features);
    let f2 = rng.pick(&features);

    let mut out = String::with_capacity(4096);
    out.push_str("# Generated TOML 1.0 manifest\n");
    out.push_str("[package]\n");
    out.push_str(&format!("name = \"svc-{owner}-{idx:04}\"\n"));
    out.push_str(&format!("version = \"{}.{}.{}\"\n", 1 + rng.range(4), rng.range(15), rng.range(30)));
    out.push_str(&format!("revision = {rev}\n"));
    out.push_str(&format!("published = {published}\n"));
    out.push_str(&format!("weight = {weight}\n"));
    out.push_str(&format!(
        "created = {year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z\n"
    ));
    out.push_str(&format!("release_date = {year:04}-{month:02}-{day:02}\n"));
    out.push_str(&format!("window_start = {hour:02}:{minute:02}:{second:02}\n"));
    out.push_str(&format!(
        "endpoint = {{ host = \"10.20.{octet_c}.{octet_d}\", port = {port}, tls = true, region = \"{region}\" }}\n"
    ));
    out.push_str(&format!(
        "tags = [\"{env_name}\", \"{region}\", \"{owner}\", \"{f0}\"]\n"
    ));
    out.push_str(&format!(
        "description = \"\"\"\nService manifest for svc-{owner}-{idx:04} in {region}.\nSupports dotted keys, inline tables, arrays of tables, and strict TOML 1.0 validation.\n\"\"\"\n"
    ));
    out.push_str(&format!(
        "notes = '''\nliteral_path = /var/lib/svc-{idx:04}\\config\nowner = {owner} ({env_name})\n'''\n\n"
    ));

    out.push_str("[service]\n");
    out.push_str(&format!("env = \"{env_name}\"\n"));
    out.push_str(&format!("retry.max_attempts = {max_attempts}\n"));
    out.push_str(&format!("retry.backoff.base_ms = {base_ms}\n"));
    out.push_str(&format!("retry.backoff.jitter = true\n"));
    out.push_str(&format!("limits.max_conns = {max_conns}\n"));
    out.push_str(&format!("limits.idle_timeout_s = {}\n", 15 + rng.range(120)));
    out.push_str(&format!("telemetry.metrics.sample_rate = {sample_rate}\n"));
    out.push_str(&format!("telemetry.metrics.tags.env = \"{env_name}\"\n"));
    out.push_str(&format!("telemetry.metrics.tags.region = \"{region}\"\n\n"));

    out.push_str("[dependencies]\n");
    out.push_str(&format!(
        "http = {{ version = \"{}.{}.{}\", features = [\"{f0}\", \"{f1}\"], optional = false }}\n",
        1 + rng.range(3),
        rng.range(10),
        rng.range(20)
    ));
    out.push_str(&format!(
        "codec = {{ version = \"{}.{}.{}\", features = [\"{f1}\", \"{f2}\"], optional = true }}\n",
        1 + rng.range(3),
        rng.range(10),
        rng.range(20)
    ));
    for d in 0..extra_deps {
        let df0 = rng.pick(&features);
        let df1 = rng.pick(&features);
        let opt = (rng.next_u64() & 1) == 0;
        out.push_str(&format!(
            "dep_{d:02} = {{ version = \"{}.{}.{}\", features = [\"{df0}\", \"{df1}\"], optional = {opt}, weight = {} }}\n",
            1 + rng.range(5),
            rng.range(20),
            rng.range(40),
            1 + rng.range(100)
        ));
    }
    out.push('\n');

    for w in 0..extra_workers {
        let q = rng.pick(&queues);
        let conc = 2 + rng.range(64);
        let batch = 16 + rng.range(512);
        let prio = 1 + rng.range(10);
        out.push_str("[[workers]]\n");
        out.push_str(&format!("name = \"worker-{idx:04}-{w:02}\"\n"));
        out.push_str(&format!("queue = \"{q}-{w:02}\"\n"));
        out.push_str(&format!("concurrency = {conc}\n"));
        out.push_str(&format!("batch_size = {batch}\n"));
        out.push_str(&format!("priority = {prio}\n"));
        out.push_str(&format!(
            "limits = {{ mem_mb = {}, cpu_ms = {}, retries = {} }}\n\n",
            128 + rng.range(2048),
            50 + rng.range(5000),
            1 + rng.range(5)
        ));
    }

    for r in 0..extra_routes {
        let method = rng.pick(&methods);
        let timeout = 100 + rng.range(4900);
        let status = if (rng.next_u64() & 3) == 0 { 202 } else { 200 };
        let cache = (rng.next_u64() & 1) == 0;
        out.push_str("[[routes]]\n");
        out.push_str(&format!("path = \"/v1/{owner}/item-{idx:04}/r{r:02}\"\n"));
        out.push_str(&format!("method = \"{method}\"\n"));
        out.push_str(&format!("timeout_ms = {timeout}\n"));
        out.push_str(&format!("expected_status = {status}\n"));
        out.push_str(&format!("cache_enabled = {cache}\n"));
        out.push_str(&format!(
            "headers = {{ x_env = \"{env_name}\", x_region = \"{region}\", max_age = {} }}\n\n",
            30 + rng.range(3600)
        ));
    }

    out
}

fn build_malformed(idx: usize) -> String {
    match idx {
        // 0..15: duplicate keys (4 variants x 4)
        0..=3 => format!(
            "[package]\nname = \"dup-scalar-{idx}\"\nversion = \"1.0.0\"\nname = \"dup-again-{idx}\"\n"
        ),
        4..=7 => format!(
            "[service]\nretry.count = {idx}\nretry.delay = 50\nretry.count = 99\n"
        ),
        8..=11 => format!(
            "[alpha]\nkey = {idx}\n[beta]\nflag = true\n[alpha]\nother = 2\n"
        ),
        12..=15 => format!(
            "[package]\nendpoint = {{ host = \"10.0.0.{idx}\", port = 80, host = \"10.0.0.9\" }}\n"
        ),
        // 16..31: invalid UTF-8 escapes / invalid escape sequences
        16..=19 => format!("[package]\nname = \"bad-escape-\\q-{idx}\"\n"),
        20..=23 => format!("[package]\nname = \"bad-unicode-\\uZZZZ-{idx}\"\n"),
        24..=27 => format!("[package]\nname = \"out-of-range-\\U00110000-{idx}\"\n"),
        28..=31 => format!("[package]\nname = \"surrogate-\\uD800-{idx}\"\n"),
        // 32..47: broken inline tables and syntax errors
        32..=35 => format!("[package]\nendpoint = {{ host = \"10.0.0.{idx}\", port = 8080\n"),
        36..=39 => format!("[package]\nendpoint = {{ host = \"10.0.0.{idx}\",\nport = 8080 }}\n"),
        40..=43 => format!("[package]\nendpoint = {{ host = \"10.0.0.{idx}\", port = 8080, }}\n"),
        44..=47 => format!("[package]\nport = 0{idx}\n"),
        _ => unreachable!(),
    }
}

pub fn generate() {
    let dir = Path::new("inputs");
    if dir.exists() {
        fs::remove_dir_all(dir).unwrap();
    }
    fs::create_dir_all(dir).unwrap();

    let mut rng = SplitMix64::new(SEED);

    // 1. 64 small cold-start config files spanning 1.5 KiB..6 KiB (1536..6144 bytes)
    let mut cold_queries = String::new();
    for i in 0..COLD_COUNT {
        let extra_routes = 2 + (i % 12);
        let extra_workers = 2 + ((i / 2) % 7);
        let extra_deps = 1 + (i % 8);
        let doc = build_manifest(&mut rng, i, extra_routes, extra_workers, extra_deps);
        let len = doc.len();
        assert!(
            (1536..=6144).contains(&len),
            "cold-{i:02} size {len} outside 1.5 KiB..6 KiB"
        );
        fs::write(cold_path(i), doc.as_bytes()).unwrap();
        let q = COLD_QUERIES[i % COLD_QUERIES.len()];
        cold_queries.push_str(q);
        cold_queries.push('\n');
    }
    fs::write("inputs/cold-queries.txt", cold_queries.as_bytes()).unwrap();

    // 2. Warm ~12 MiB batch of 1,024 nested TOML configs
    let mut warm_queries = String::new();
    let mut total_warm_bytes = 0usize;
    for i in 0..WARM_COUNT {
        let doc = build_manifest(&mut rng, 1000 + i, 30, 20, 25);
        total_warm_bytes += doc.len();
        fs::write(warm_path(i), doc.as_bytes()).unwrap();
        for j in 0..WARM_QUERIES_PER_DOC {
            let q = WARM_QUERY_PATTERNS[(i + j) % WARM_QUERY_PATTERNS.len()];
            warm_queries.push_str(q);
            warm_queries.push('\n');
        }
    }
    assert!(
        total_warm_bytes >= 12 * 1024 * 1024 && total_warm_bytes <= 13 * 1024 * 1024,
        "warm batch size {total_warm_bytes} not ~12 MiB"
    );
    fs::write("inputs/warm-queries.txt", warm_queries.as_bytes()).unwrap();

    // 3. 48 malformed TOML files (+ 12 missing paths + 4 nonexistent files = 64 negative cases)
    for i in 0..NEG_FILE_COUNT {
        let doc = build_malformed(i);
        fs::write(neg_path(i), doc.as_bytes()).unwrap();
    }
}
