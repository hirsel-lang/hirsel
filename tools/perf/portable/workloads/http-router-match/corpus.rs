use std::fs;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.pick(i + 1));
        }
    }
}

const RESOURCES: [&str; 16] = [
    "users",
    "repos",
    "orgs",
    "issues",
    "pulls",
    "deployments",
    "nodes",
    "pods",
    "namespaces",
    "projects",
    "jobs",
    "runs",
    "teams",
    "secrets",
    "events",
    "services",
];
const ROUTES: [(&str, &str); 24] = [
    ("GET", ""),
    ("GET", "/{id}"),
    ("GET", "/search"),
    ("POST", ""),
    ("POST", "/{id}/labels"),
    ("GET", "/{id}/labels/{name}"),
    ("GET", "/files/blobs/{rest...}"),
    ("HEAD", "/search"),
    ("GET", "/watch"),
    ("GET", "/stats"),
    ("GET", "/history"),
    ("GET", "/permissions"),
    ("POST", "/sync"),
    ("PATCH", "/{id}"),
    ("PUT", "/{id}"),
    ("GET", "/{id}/events"),
    ("GET", "/{id}/versions"),
    ("DELETE", "/{id}"),
    ("GET", "/{id}/versions/{name}"),
    ("PUT", "/{id}/labels/{name}"),
    ("PATCH", "/{id}/versions/{name}"),
    ("DELETE", "/{id}/labels/{name}"),
    ("GET", "/archive/tree/{rest...}"),
    ("POST", "/uploads/path/{rest...}"),
];

fn route(i: usize) -> (&'static str, String) {
    let (method, suffix) = ROUTES[i % 24];
    (method, format!("/api/v1/{}{suffix}", RESOURCES[i / 24]))
}

fn stream(row: &str, rng: &mut SplitMix64) -> String {
    let size = if row == "small" { 8 } else { 384 };
    let mut ranks = Vec::new();
    for i in 0..size {
        ranks.extend(std::iter::repeat(i).take(10000 / (i + 1)));
    }
    let count = if row == "mix" { 262144 } else { 32768 };
    let mut queries = Vec::with_capacity(count);
    for j in 0..count {
        let kind = match row {
            "mix" | "small" if j < count * 3 / 4 => "hit",
            "mix" | "small" if j < (count * 95 + 50) / 100 => "miss",
            "mix" | "small" => "method",
            _ => row,
        };
        let idx = match kind {
            "static" => rng.pick(16) * 24 + [0, 2, 3, 7, 8, 9, 10, 11, 12][rng.pick(9)],
            "one" => rng.pick(16) * 24 + [1, 4, 13, 14, 15, 16, 17][rng.pick(7)],
            "many" => rng.pick(16) * 24 + [5, 18, 19, 20, 21][rng.pick(5)],
            "tail" => rng.pick(16) * 24 + [6, 22, 23][rng.pick(3)],
            "head" => rng.pick(16) * 24 + [0, 1, 5, 6, 8, 9, 10, 11, 15, 16, 18, 22][rng.pick(12)],
            "escaped" => rng.pick(16) * 24 + [1, 5, 6, 18, 19, 20, 21][rng.pick(7)],
            _ => ranks[rng.pick(ranks.len())],
        };
        let (mut method, template) = route(idx);
        let id = rng.next() as u32;
        let name = rng.next() as u32;
        let mut path = template
            .replace("{id}", &format!("r{id}"))
            .replace("{name}", &format!("v{name}"))
            .replace("{rest...}", &format!("src/{id}/part-{name}.txt"));
        match kind {
            "hit" if method == "GET" && rng.pick(8) == 0 => method = "HEAD",
            "head" => method = "HEAD",
            "method" => method = "OPTIONS",
            "miss" => path = format!("/api/v1/{}/r{id}/absent-{name}", RESOURCES[idx / 24]),
            "escaped" => {
                path = path.replacen("/api/", "/%61pi/", 1);
                path = path.replace(&id.to_string(), &format!("{id}%2F%C3%A9%25"));
            }
            "refused" => match rng.pick(9) {
                0 => method = "",
                1 => method = "G ET",
                n => path.push_str(&format!(
                    "/{id}/{}",
                    ["..", "%2e.", "%", "%aZ", "/x", "%ff", "."][n - 2]
                )),
            },
            _ => (),
        }
        queries.push(format!("{method}\t{path}\n"));
    }
    rng.shuffle(&mut queries);
    queries.concat()
}

pub fn generate() {
    let mut rng = SplitMix64(0x524f5554);
    let mut routes = String::new();
    let mut probes = String::new();
    for i in 0..384 {
        let (method, path) = route(i);
        let concrete = path
            .replace("{id}", "234")
            .replace("{name}", "version")
            .replace("{rest...}", "branch/file");
        probes.push_str(&format!("{method}\t{concrete}\n"));
        routes.push_str(&format!("{method}\t{path}\n"));
    }
    fs::write("probes.tsv", probes).unwrap();
    fs::write("routes.tsv", routes).unwrap();
    for row in [
        "mix", "static", "one", "many", "tail", "miss", "method", "head", "escaped", "refused",
        "small",
    ] {
        fs::write(format!("{row}.tsv"), stream(row, &mut rng)).unwrap();
    }
}
