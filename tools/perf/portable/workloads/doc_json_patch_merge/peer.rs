use json_patch::{merge, patch, Patch};
use serde_json::{Map, Number, Value};
use std::convert::TryInto;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x4a504154;
const DOC_COUNT: usize = 4096;
const NEG_COUNT: usize = 256;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.next() as usize % (hi - lo + 1))
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.next() as usize % xs.len()]
    }
}

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(Self::K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                Self::compress(&mut self.state, &blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let blk: &[u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.state, blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let bit_len = self.total_len * 8;
        self.update(&[0x80]);
        if self.buf_len > 56 {
            let pad = [0u8; 64];
            let rem = 64 - self.buf_len;
            self.update(&pad[..rem]);
        }
        let pad = [0u8; 56];
        let rem = 56 - self.buf_len;
        self.update(&pad[..rem]);
        self.update(&bit_len.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

fn escape_ptr(seg: &str) -> String {
    seg.replace('~', "~0").replace('/', "~1")
}

fn join_ptr(base: &str, seg: &str) -> String {
    format!("{base}/{}", escape_ptr(seg))
}

fn rand_scalar(rng: &mut Rng, tag: usize) -> Value {
    match rng.next() % 5 {
        0 => Value::Number(Number::from((rng.next() as i64 % 200_000) - 50_000)),
        1 => {
            let whole = (rng.next() as i64 % 500) - 250;
            let frac = [0.125f64, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875][rng.next() as usize % 7];
            let f = if whole < 0 { whole as f64 - frac } else { whole as f64 + frac };
            Value::Number(Number::from_f64(f).unwrap())
        }
        2 => Value::Bool((rng.next() & 1) == 0),
        3 => Value::Null,
        _ => {
            let prefixes = [
                "svc", "edge", "cluster", "region", "policy", "route~v1", "tls/cert", "node_ok",
                "store-shard", "api/v2~beta",
            ];
            let p = rng.pick(&prefixes);
            Value::String(format!("{p}-{tag}-{:06x}", rng.next() & 0xffffff))
        }
    }
}

fn rand_non_null_scalar(rng: &mut Rng, tag: usize) -> Value {
    match rng.next() % 4 {
        0 => Value::Number(Number::from((rng.next() as i64 % 200_000) - 50_000)),
        1 => {
            let whole = (rng.next() as i64 % 500) - 250;
            let frac = [0.125f64, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875][rng.next() as usize % 7];
            let f = if whole < 0 { whole as f64 - frac } else { whole as f64 + frac };
            Value::Number(Number::from_f64(f).unwrap())
        }
        2 => Value::Bool((rng.next() & 1) == 0),
        _ => {
            let prefixes = ["svc", "edge", "shard", "route~0", "path/a", "cfg-val"];
            let p = rng.pick(&prefixes);
            Value::String(format!("{p}-{tag}-{:06x}", rng.next() & 0xffffff))
        }
    }
}

fn rand_small_obj(rng: &mut Rng, tag: usize) -> Value {
    let mut m = Map::new();
    m.insert("id".to_string(), Value::Number(Number::from((tag as u64) * 7 + (rng.next() % 97))));
    m.insert("host".to_string(), Value::String(format!("node-{:04x}.internal", rng.next() & 0xffff)));
    m.insert("port".to_string(), Value::Number(Number::from(8000 + (rng.next() % 2000))));
    m.insert("weight".to_string(), Value::Number(Number::from(1 + (rng.next() % 100))));
    m.insert("enabled".to_string(), Value::Bool((rng.next() & 1) == 0));
    m.insert("tls/cert~v1".to_string(), Value::String(format!("pem-{:08x}", rng.next() & 0xffffffff)));
    Value::Object(m)
}

fn build_service_config(rng: &mut Rng, doc_idx: usize) -> Value {
    let mut root = Map::new();
    root.insert("service".to_string(), Value::String(format!("store-api-{doc_idx:04}")));
    root.insert("env".to_string(), Value::String((*rng.pick(&["prod", "staging", "canary"])).to_string()));
    root.insert("version".to_string(), Value::Number(Number::from(1 + (doc_idx as u64 % 50))));
    root.insert("tls/cert~v1".to_string(), Value::String(format!("cert-{doc_idx}-{:08x}", rng.next() & 0xffffffff)));
    root.insert("routes~0/v1".to_string(), Value::String(format!("/v1/doc/{doc_idx}")));

    // Nested depth 3..8 chain
    let target_depth = rng.range(3, 8);
    let mut chain = Map::new();
    chain.insert("leaf_flag".to_string(), Value::Bool(true));
    chain.insert("leaf_num".to_string(), Value::Number(Number::from(doc_idx as u64 * 13)));
    chain.insert("a/b~c".to_string(), Value::String(format!("deep-{doc_idx}")));
    let mut arr = Vec::new();
    for k in 0..rng.range(4, 8) {
        arr.push(rand_scalar(rng, k));
    }
    chain.insert("items".to_string(), Value::Array(arr));
    let mut cur = Value::Object(chain);
    for d in (1..target_depth).rev() {
        let mut wrap = Map::new();
        wrap.insert("level".to_string(), Value::Number(Number::from(d as u64)));
        wrap.insert("tag".to_string(), Value::String(format!("lvl-{d}-{:04x}", rng.next() & 0xffff)));
        wrap.insert("next".to_string(), cur);
        if d % 2 == 0 {
            wrap.insert(format!("k~{d}/v"), rand_non_null_scalar(rng, d));
        }
        cur = Value::Object(wrap);
    }
    root.insert("cfg".to_string(), cur);

    // Clusters array of backend objects
    let n_clusters = rng.range(4, 8);
    let mut clusters = Vec::with_capacity(n_clusters);
    for c in 0..n_clusters {
        let mut cl = Map::new();
        cl.insert("name".to_string(), Value::String(format!("cluster-{c}-{}", doc_idx % 16)));
        cl.insert("timeout_ms".to_string(), Value::Number(Number::from(100 + (rng.next() % 4900))));
        cl.insert("retries".to_string(), Value::Number(Number::from(1 + (rng.next() % 5))));
        let n_back = rng.range(4, 7);
        let mut backends = Vec::with_capacity(n_back);
        for b in 0..n_back {
            backends.push(rand_small_obj(rng, c * 10 + b));
        }
        cl.insert("backends".to_string(), Value::Array(backends));
        let mut labels = Map::new();
        for l in 0..rng.range(4, 9) {
            labels.insert(format!("lbl_{l:02}"), rand_non_null_scalar(rng, l));
        }
        labels.insert("zone/az~0".to_string(), Value::String(format!("eu-west-{}", 1 + (rng.next() % 3))));
        cl.insert("labels".to_string(), Value::Object(labels));
        clusters.push(Value::Object(cl));
    }
    root.insert("clusters".to_string(), Value::Array(clusters));

    // Endpoints & limits
    let mut endpoints = Vec::new();
    for e in 0..rng.range(6, 14) {
        endpoints.push(Value::String(format!("https://ep-{e:02}.svc-{doc_idx:04}.internal/api")));
    }
    root.insert("endpoints".to_string(), Value::Array(endpoints));

    let mut limits = Map::new();
    for k in 0..rng.range(16, 28) {
        limits.insert(format!("limit_{k:02}"), Value::Number(Number::from(64 + (rng.next() % 65536))));
    }
    root.insert("limits".to_string(), Value::Object(limits));

    Value::Object(root)
}

fn build_merge_tree_node(rng: &mut Rng, depth: usize, max_depth: usize, doc_idx: usize) -> Value {
    let mut m = Map::new();
    let n_scalars = rng.range(3, 6);
    for s in 0..n_scalars {
        m.insert(format!("s_{s}"), rand_scalar(rng, doc_idx + s));
    }
    if depth == 1 || depth == 3 {
        m.insert("a/b~c".to_string(), rand_non_null_scalar(rng, depth));
        m.insert("x~0/y~1".to_string(), Value::String(format!("esc-{doc_idx}-{depth}")));
    }
    let mut nums = Vec::new();
    for _k in 0..rng.range(4, 8) {
        nums.push(Value::Number(Number::from((rng.next() % 10000) as u64)));
    }
    m.insert("arr".to_string(), Value::Array(nums));
    if depth < max_depth {
        let branches = if depth <= 2 { rng.range(2, 3) } else { rng.range(1, 2) };
        for b in 0..branches {
            m.insert(
                format!("sub_{b}"),
                build_merge_tree_node(rng, depth + 1, max_depth, doc_idx + b),
            );
        }
    }
    Value::Object(m)
}

fn build_entity_merge_doc(rng: &mut Rng, doc_idx: usize) -> Value {
    let max_depth = rng.range(4, 7);
    let mut root = Map::new();
    root.insert("kind".to_string(), Value::String("entity_tree".to_string()));
    root.insert("doc_id".to_string(), Value::Number(Number::from(doc_idx as u64)));
    root.insert("tls/cert~v1".to_string(), Value::String(format!("ent-{doc_idx:04}")));
    root.insert("tree".to_string(), build_merge_tree_node(rng, 1, max_depth, doc_idx));
    let mut extras = Map::new();
    for k in 0..rng.range(28, 44) {
        extras.insert(format!("prop_{k:02}"), rand_scalar(rng, k));
    }
    root.insert("meta".to_string(), Value::Object(extras));
    let mut tags = Vec::new();
    for t in 0..rng.range(6, 14) {
        tags.push(Value::String(format!("tag-{t}-{:04x}", rng.next() & 0xffff)));
    }
    root.insert("tags".to_string(), Value::Array(tags));
    Value::Object(root)
}

fn build_wide_object_doc(rng: &mut Rng, doc_idx: usize) -> Value {
    let n_keys = rng.range(96, 208);
    let mut root = Map::new();
    root.insert("kind".to_string(), Value::String("wide_sparse".to_string()));
    root.insert("k~0/00".to_string(), Value::String(format!("wide-esc0-{doc_idx}")));
    root.insert("k~1/01".to_string(), Value::Number(Number::from(doc_idx as u64 * 17)));

    for k in 0..n_keys {
        let key = format!("f_{k:03}");
        if k % 11 == 0 {
            let mut sub = Map::new();
            for j in 0..rng.range(4, 10) {
                sub.insert(format!("m_{j:02}"), rand_non_null_scalar(rng, k + j));
            }
            sub.insert("nested".to_string(), rand_small_obj(rng, k));
            root.insert(key, Value::Object(sub));
        } else if k % 13 == 0 {
            let mut arr = Vec::new();
            for j in 0..rng.range(4, 9) {
                arr.push(rand_non_null_scalar(rng, j));
            }
            root.insert(key, Value::Array(arr));
        } else {
            root.insert(key, rand_scalar(rng, k));
        }
    }

    let mut wide_sub = Map::new();
    for j in 0..rng.range(48, 84) {
        wide_sub.insert(format!("w_{j:03}"), rand_non_null_scalar(rng, j));
    }
    root.insert("wide_sub".to_string(), Value::Object(wide_sub));
    Value::Object(root)
}

fn collect_paths(
    val: &Value,
    prefix: &str,
    depth: usize,
    objs: &mut Vec<String>,
    arrs: &mut Vec<(String, usize)>,
    scalars: &mut Vec<String>,
    removable: &mut Vec<String>,
) {
    match val {
        Value::Object(map) => {
            objs.push(prefix.to_string());
            if !prefix.is_empty() && depth >= 2 && map.len() <= 8 {
                removable.push(prefix.to_string());
            }
            for (k, v) in map {
                let p = join_ptr(prefix, k);
                if map.len() > 2 && !matches!(v, Value::Object(_) | Value::Array(_)) {
                    removable.push(p.clone());
                }
                collect_paths(v, &p, depth + 1, objs, arrs, scalars, removable);
            }
        }
        Value::Array(xs) => {
            arrs.push((prefix.to_string(), xs.len()));
            for (idx, v) in xs.iter().enumerate() {
                let p = format!("{prefix}/{idx}");
                collect_paths(v, &p, depth + 1, objs, arrs, scalars, removable);
            }
        }
        _ => {
            if !prefix.is_empty() {
                scalars.push(prefix.to_string());
            }
        }
    }
}

fn generate_rfc6902_patch(rng: &mut Rng, base: &Value, doc_idx: usize) -> Value {
    let mut cur = base.clone();
    let target_ops = match doc_idx % 3 {
        0 => rng.range(24, 96),
        1 => rng.range(16, 72),
        _ => rng.range(32, 128),
    };
    let mut ops_json: Vec<Value> = Vec::with_capacity(target_ops);

    let try_apply = |cur: &mut Value, op_val: Value, ops_json: &mut Vec<Value>| -> bool {
        let single = Value::Array(vec![op_val.clone()]);
        if let Ok(parsed) = serde_json::from_value::<Patch>(single) {
            let mut next = cur.clone();
            if patch(&mut next, &parsed.0).is_ok() {
                *cur = next;
                ops_json.push(op_val);
                return true;
            }
        }
        false
    };

    for step in 0..target_ops {
        let mut objs = Vec::new();
        let mut arrs = Vec::new();
        let mut scalars = Vec::new();
        let mut removable = Vec::new();
        collect_paths(&cur, "", 0, &mut objs, &mut arrs, &mut scalars, &mut removable);

        let choice = rng.next() % 100;
        let applied = if choice < 14 && !scalars.is_empty() {
            // test op
            let p = rng.pick(&scalars).clone();
            let val = cur.pointer(&p).unwrap().clone();
            let mut op = Map::new();
            op.insert("op".into(), Value::String("test".into()));
            op.insert("path".into(), Value::String(p));
            op.insert("value".into(), val);
            try_apply(&mut cur, Value::Object(op), &mut ops_json)
        } else if choice < 38 && !scalars.is_empty() {
            // replace op
            let p = rng.pick(&scalars).clone();
            let mut op = Map::new();
            op.insert("op".into(), Value::String("replace".into()));
            op.insert("path".into(), Value::String(p));
            op.insert("value".into(), rand_scalar(rng, step));
            try_apply(&mut cur, Value::Object(op), &mut ops_json)
        } else if choice < 56 && !arrs.is_empty() {
            // array add (/- append or splice at 0/mid/end)
            let (ap, alen) = rng.pick(&arrs).clone();
            let seg = if alen == 0 || (rng.next() % 2 == 0) {
                "-".to_string()
            } else {
                format!("{}", rng.next() as usize % (alen + 1))
            };
            let mut op = Map::new();
            op.insert("op".into(), Value::String("add".into()));
            op.insert("path".into(), Value::String(format!("{ap}/{seg}")));
            op.insert("value".into(), rand_non_null_scalar(rng, step));
            try_apply(&mut cur, Value::Object(op), &mut ops_json)
        } else if choice < 72 && !objs.is_empty() {
            // object add (new key including escaped ~ and /, or overwrite existing)
            let obj_p = rng.pick(&objs).clone();
            let new_key = match step % 4 {
                0 => format!("add~{step}/k"),
                1 => format!("p_{:03}", rng.next() % 200),
                2 => format!("esc/a~b_{step}"),
                _ => format!("f_{:03}", rng.next() % 160),
            };
            let mut op = Map::new();
            op.insert("op".into(), Value::String("add".into()));
            op.insert("path".into(), Value::String(join_ptr(&obj_p, &new_key)));
            let val = if step % 7 == 0 {
                rand_small_obj(rng, step)
            } else {
                rand_scalar(rng, step)
            };
            op.insert("value".into(), val);
            try_apply(&mut cur, Value::Object(op), &mut ops_json)
        } else if choice < 82 && !removable.is_empty() {
            // remove op (either removable object key or non-empty array element)
            if !arrs.is_empty() && (rng.next() % 3 == 0) {
                let (ap, alen) = rng.pick(&arrs).clone();
                if alen > 1 {
                    let idx = rng.next() as usize % alen;
                    let mut op = Map::new();
                    op.insert("op".into(), Value::String("remove".into()));
                    op.insert("path".into(), Value::String(format!("{ap}/{idx}")));
                    try_apply(&mut cur, Value::Object(op), &mut ops_json)
                } else {
                    false
                }
            } else {
                let p = rng.pick(&removable).clone();
                let mut op = Map::new();
                op.insert("op".into(), Value::String("remove".into()));
                op.insert("path".into(), Value::String(p));
                try_apply(&mut cur, Value::Object(op), &mut ops_json)
            }
        } else if choice < 91 && !scalars.is_empty() && !objs.is_empty() {
            // copy op
            let from = rng.pick(&scalars).clone();
            let dst_obj = rng.pick(&objs).clone();
            let dst_key = format!("cp~{step}/v");
            let mut op = Map::new();
            op.insert("op".into(), Value::String("copy".into()));
            op.insert("from".into(), Value::String(from));
            op.insert("path".into(), Value::String(join_ptr(&dst_obj, &dst_key)));
            try_apply(&mut cur, Value::Object(op), &mut ops_json)
        } else if !removable.is_empty() && !objs.is_empty() {
            // move op (ensure target is not inside source)
            let from = rng.pick(&removable).clone();
            let dst_obj = rng.pick(&objs).clone();
            let dst_key = format!("mv~{step}/v");
            let to = join_ptr(&dst_obj, &dst_key);
            if !to.starts_with(&format!("{from}/")) && to != from {
                let mut op = Map::new();
                op.insert("op".into(), Value::String("move".into()));
                op.insert("from".into(), Value::String(from));
                op.insert("path".into(), Value::String(to));
                try_apply(&mut cur, Value::Object(op), &mut ops_json)
            } else {
                false
            }
        } else {
            false
        };

        if !applied {
            // Fallback guaranteed-valid add on root object
            let mut op = Map::new();
            op.insert("op".into(), Value::String("add".into()));
            op.insert("path".into(), Value::String(join_ptr("", &format!("fb~{step}/x"))));
            op.insert("value".into(), rand_non_null_scalar(rng, step));
            assert!(try_apply(&mut cur, Value::Object(op), &mut ops_json));
        }
    }

    Value::Array(ops_json)
}

fn generate_rfc7396_merge(rng: &mut Rng, base: &Value, depth: usize, doc_idx: usize) -> Value {
    let Value::Object(map) = base else {
        return rand_non_null_scalar(rng, depth);
    };
    let mut patch_map = Map::new();
    let keys: Vec<&String> = map.keys().collect();
    let budget = if keys.len() > 40 {
        // Wide object sparse merge
        rng.range(10, 28).min(keys.len())
    } else {
        rng.range(2, 6).min(keys.len())
    };
    for k_i in 0..budget {
        let key = keys[(rng.next() as usize + k_i * 7) % keys.len()];
        let val = &map[key];
        let roll = rng.next() % 100;
        if roll < 22 {
            // null-driven member deletion
            patch_map.insert(key.clone(), Value::Null);
        } else if matches!(val, Value::Object(_)) && depth < 6 && roll < 78 {
            // recursive object merge
            patch_map.insert(key.clone(), generate_rfc7396_merge(rng, val, depth + 1, doc_idx));
        } else if matches!(val, Value::Array(_)) && roll < 65 {
            // array replacement
            let mut arr = Vec::new();
            for j in 0..rng.range(2, 6) {
                arr.push(rand_non_null_scalar(rng, j + depth));
            }
            patch_map.insert(key.clone(), Value::Array(arr));
        } else if roll < 92 {
            // scalar replacement
            patch_map.insert(key.clone(), rand_non_null_scalar(rng, k_i + depth));
        } else {
            // type transition to nested object
            patch_map.insert(key.clone(), rand_small_obj(rng, k_i + depth));
        }
    }
    // Insert new nested members and a null-delete for a non-existent key
    let ins_count = if depth == 0 { rng.range(2, 5) } else { rng.range(1, 2) };
    for j in 0..ins_count {
        let k = if j == 0 && depth <= 1 {
            format!("merged~{depth}/k{j}")
        } else {
            format!("ins_{depth}_{j}_{}", doc_idx % 32)
        };
        if j == 0 && depth < 3 {
            let mut sub = Map::new();
            sub.insert("added".into(), rand_non_null_scalar(rng, j));
            sub.insert("gone_absent".into(), Value::Null);
            patch_map.insert(k, Value::Object(sub));
        } else {
            patch_map.insert(k, rand_non_null_scalar(rng, j));
        }
    }
    patch_map.insert(format!("absent_del_{depth}"), Value::Null);
    Value::Object(patch_map)
}

fn generate_negative_patch(rng: &mut Rng, base: &Value, neg_idx: usize) -> Value {
    // Apply 3..7 valid mutations first so atomic rollback is genuinely tested
    let mut cur = base.clone();
    let mut ops: Vec<Value> = Vec::new();
    let pre_ops = rng.range(3, 7);
    for s in 0..pre_ops {
        let mut op = Map::new();
        op.insert("op".into(), Value::String("add".into()));
        op.insert("path".into(), Value::String(format!("/pre_mut_{s}")));
        op.insert("value".into(), rand_non_null_scalar(rng, s));
        let single = Value::Array(vec![Value::Object(op.clone())]);
        let parsed: Patch = serde_json::from_value(single).unwrap();
        patch(&mut cur, &parsed.0).unwrap();
        ops.push(Value::Object(op));
    }

    let mut objs = Vec::new();
    let mut arrs = Vec::new();
    let mut scalars = Vec::new();
    let mut removable = Vec::new();
    collect_paths(&cur, "", 0, &mut objs, &mut arrs, &mut scalars, &mut removable);

    let fail_op = match neg_idx % 4 {
        0 => {
            // Failing test op on existing scalar
            let p = scalars.first().cloned().unwrap_or_else(|| "/pre_mut_0".to_string());
            let mut op = Map::new();
            op.insert("op".into(), Value::String("test".into()));
            op.insert("path".into(), Value::String(p));
            op.insert("value".into(), Value::String("__definitely_mismatch__".into()));
            Value::Object(op)
        }
        1 => {
            // Missing parent pointer
            let mut op = Map::new();
            op.insert("op".into(), Value::String("add".into()));
            op.insert("path".into(), Value::String("/no_such_parent/missing/leaf".into()));
            op.insert("value".into(), Value::Number(Number::from(1)));
            Value::Object(op)
        }
        2 => {
            // Out-of-bounds array index
            let (ap, alen) = arrs.first().cloned().unwrap_or_else(|| ("/endpoints".to_string(), 0));
            let mut op = Map::new();
            op.insert("op".into(), Value::String("add".into()));
            op.insert("path".into(), Value::String(format!("{ap}/{}", alen + 3)));
            op.insert("value".into(), Value::Number(Number::from(42)));
            Value::Object(op)
        }
        _ => {
            // Move into descendant
            let target_obj = objs
                .iter()
                .find(|p| !p.is_empty())
                .cloned()
                .unwrap_or_else(|| "/cfg".to_string());
            let mut op = Map::new();
            op.insert("op".into(), Value::String("move".into()));
            op.insert("from".into(), Value::String(target_obj.clone()));
            op.insert("path".into(), Value::String(format!("{target_obj}/into_self_child")));
            Value::Object(op)
        }
    };
    ops.push(fail_op);

    // Double-check atomic refusal right here
    let mut check_doc = base.clone();
    let parsed: Patch = serde_json::from_value(Value::Array(ops.clone())).unwrap();
    assert!(patch(&mut check_doc, &parsed.0).is_err(), "negative case {neg_idx} unexpectedly succeeded");
    assert_eq!(check_doc, *base, "negative case {neg_idx} mutated base state");

    Value::Array(ops)
}

fn write_records(path: &str, records: &[Vec<u8>]) {
    let mut f = File::create(path).unwrap();
    for r in records {
        f.write_all(&(r.len() as u32).to_le_bytes()).unwrap();
        f.write_all(r).unwrap();
    }
}

fn read_records(path: &str) -> Vec<Vec<u8>> {
    let bytes = fs::read(path).unwrap();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < bytes.len() {
        let n = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        out.push(bytes[at..at + n].to_vec());
        at += n;
    }
    out
}

fn hash_canonical_values(vals: &[Value]) -> String {
    let mut h = Sha256::new();
    let mut buf = Vec::with_capacity(16384);
    for v in vals {
        buf.clear();
        serde_json::to_writer(&mut buf, v).unwrap();
        h.update(&(buf.len() as u32).to_le_bytes());
        h.update(&buf);
    }
    h.finish_hex()
}

fn perf_ctl(dir: Option<&str>, cmd: &str) {
    let Some(dir) = dir else { return };
    let ctl = format!("{dir}/perf.ctl");
    if !Path::new(&ctl).exists() {
        return;
    }
    let mut f = OpenOptions::new().write(true).open(&ctl).unwrap();
    f.write_all(cmd.as_bytes()).unwrap();
    drop(f);
    let mut a = OpenOptions::new().read(true).open(format!("{dir}/perf.ack")).unwrap();
    let mut b = [0u8; 5];
    a.read_exact(&mut b).unwrap();
    assert_eq!(&b, b"ack\n\0");
}

fn generate(dir: &str) {
    fs::create_dir_all(dir).unwrap();
    let mut rng = Rng::new(SEED);
    let mut bases = Vec::with_capacity(DOC_COUNT);
    let mut patches = Vec::with_capacity(DOC_COUNT);
    let mut merges = Vec::with_capacity(DOC_COUNT);

    let mut min_base = usize::MAX;
    let mut max_base = 0usize;
    let mut total_bytes = 0usize;

    for i in 0..DOC_COUNT {
        let base = match i % 3 {
            0 => build_service_config(&mut rng, i),
            1 => build_entity_merge_doc(&mut rng, i),
            _ => build_wide_object_doc(&mut rng, i),
        };
        let p = generate_rfc6902_patch(&mut rng, &base, i);
        let m = generate_rfc7396_merge(&mut rng, &base, 0, i);

        let b_bytes = serde_json::to_vec(&base).unwrap();
        let p_bytes = serde_json::to_vec(&p).unwrap();
        let m_bytes = serde_json::to_vec(&m).unwrap();
        min_base = min_base.min(b_bytes.len());
        max_base = max_base.max(b_bytes.len());
        total_bytes += b_bytes.len() + p_bytes.len() + m_bytes.len();
        bases.push(b_bytes);
        patches.push(p_bytes);
        merges.push(m_bytes);
    }

    let mut neg_bases = Vec::with_capacity(NEG_COUNT);
    let mut neg_patches = Vec::with_capacity(NEG_COUNT);
    for i in 0..NEG_COUNT {
        let base = match i % 3 {
            0 => build_service_config(&mut rng, DOC_COUNT + i),
            1 => build_entity_merge_doc(&mut rng, DOC_COUNT + i),
            _ => build_wide_object_doc(&mut rng, DOC_COUNT + i),
        };
        let np = generate_negative_patch(&mut rng, &base, i);
        let b_bytes = serde_json::to_vec(&base).unwrap();
        let p_bytes = serde_json::to_vec(&np).unwrap();
        total_bytes += b_bytes.len() + p_bytes.len();
        neg_bases.push(b_bytes);
        neg_patches.push(p_bytes);
    }

    write_records(&format!("{dir}/base.bin"), &bases);
    write_records(&format!("{dir}/patch.bin"), &patches);
    write_records(&format!("{dir}/merge.bin"), &merges);
    write_records(&format!("{dir}/negative-base.bin"), &neg_bases);
    write_records(&format!("{dir}/negative-patch.bin"), &neg_patches);
    eprintln!(
        "generated {} docs + {} negative: total_json_bytes={} ({:.2} MiB), base_range={}..{} B",
        DOC_COUNT,
        NEG_COUNT,
        total_bytes,
        total_bytes as f64 / (1024.0 * 1024.0),
        min_base,
        max_base
    );
}

fn verify(dir: &str) {
    let base_raw = read_records(&format!("{dir}/base.bin"));
    let patch_raw = read_records(&format!("{dir}/patch.bin"));
    let merge_raw = read_records(&format!("{dir}/merge.bin"));
    let neg_base_raw = read_records(&format!("{dir}/negative-base.bin"));
    let neg_patch_raw = read_records(&format!("{dir}/negative-patch.bin"));

    let bases: Vec<Value> = base_raw.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
    let patches: Vec<Patch> = patch_raw.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
    let merges: Vec<Value> = merge_raw.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();

    let base_digest = hash_canonical_values(&bases);

    let mut patched_docs = bases.clone();
    for (doc, p) in patched_docs.iter_mut().zip(patches.iter()) {
        patch(doc, &p.0).unwrap();
    }
    let patched_digest = hash_canonical_values(&patched_docs);

    let mut merged_docs = bases;
    for (doc, m) in merged_docs.iter_mut().zip(merges.iter()) {
        merge(doc, m);
    }
    let merged_digest = hash_canonical_values(&merged_docs);

    let mut neg_after = Vec::with_capacity(neg_base_raw.len());
    for (nb, np) in neg_base_raw.iter().zip(neg_patch_raw.iter()) {
        let orig: Value = serde_json::from_slice(nb).unwrap();
        let mut cur = orig.clone();
        let p: Patch = serde_json::from_slice(np).unwrap();
        assert!(patch(&mut cur, &p.0).is_err(), "negative sequence accepted");
        assert_eq!(cur, orig, "negative sequence mutated base document");
        neg_after.push(cur);
    }
    let neg_digest = hash_canonical_values(&neg_after);

    println!("base {} {base_digest}", base_raw.len());
    println!("patched {} {patched_digest}", patch_raw.len());
    println!("merged {} {merged_digest}", merge_raw.len());
    println!("negative {} {neg_digest}", neg_base_raw.len());
}

fn timed(dir: &str, op: &str, profile: bool, fifo: Option<&str>) {
    let base_raw = read_records(&format!("{dir}/base.bin"));
    let mut work: Vec<Value> = base_raw.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
    let units = work.len();

    if op == "patched" {
        let patch_raw = read_records(&format!("{dir}/patch.bin"));
        let patches: Vec<Patch> = patch_raw.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
        let passes = if profile { 4usize } else { 1usize };
        let backups = if passes > 1 { Some(work.clone()) } else { None };
        let mut total_units = 0usize;
        perf_ctl(fifo, "enable\n");
        let start = Instant::now();
        for pass in 0..passes {
            if pass > 0 {
                work.clone_from(backups.as_ref().unwrap());
            }
            for (doc, p) in work.iter_mut().zip(patches.iter()) {
                patch(doc, &p.0).unwrap();
                total_units += 1;
            }
        }
        let ns = start.elapsed().as_nanos();
        perf_ctl(fifo, "disable\n");
        let digest = hash_canonical_values(&work);
        println!("{{\"op\":\"patched\",\"units\":{total_units},\"digest\":\"{digest}\",\"kernel_ns\":{ns}}}");
    } else if op == "merged" {
        let merge_raw = read_records(&format!("{dir}/merge.bin"));
        let merges: Vec<Value> = merge_raw.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
        let passes = if profile { 4usize } else { 1usize };
        let backups = if passes > 1 { Some(work.clone()) } else { None };
        let mut total_units = 0usize;
        perf_ctl(fifo, "enable\n");
        let start = Instant::now();
        for pass in 0..passes {
            if pass > 0 {
                work.clone_from(backups.as_ref().unwrap());
            }
            for (doc, m) in work.iter_mut().zip(merges.iter()) {
                merge(doc, m);
                total_units += 1;
            }
        }
        let ns = start.elapsed().as_nanos();
        perf_ctl(fifo, "disable\n");
        let digest = hash_canonical_values(&work);
        println!("{{\"op\":\"merged\",\"units\":{total_units},\"digest\":\"{digest}\",\"kernel_ns\":{ns}}}");
    } else {
        panic!("unknown op: {op} (units={units})");
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let op = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let dir = args.get(2).map(|s| s.as_str()).unwrap_or(".");
    if op == "generate" {
        generate(dir);
    } else if op == "verify" {
        verify(dir);
    } else {
        let arg3 = args.get(3).map(|s| s.as_str());
        let profile = arg3 == Some("profile");
        let fifo = if profile { None } else { arg3 };
        timed(dir, op, profile, fifo);
    }
}
