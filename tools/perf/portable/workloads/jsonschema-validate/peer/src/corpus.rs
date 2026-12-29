use std::fs;

pub const FAMILIES: [&str; 4] = ["tree", "config", "orders", "readings"];
const VARIANTS: u64 = 8;
const VALID: u64 = 192;
const INVALID: u64 = 64;
const WORDS: [&str; 12] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet",
    "kilo", "lima",
];
const KINDS: [&str; 8] = [
    "literal", "name", "call", "block", "unary", "binary", "index", "let",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn word(&mut self) -> &'static str {
        WORDS[self.below(WORDS.len() as u64) as usize]
    }
}

fn join(n: u64, mut f: impl FnMut(u64) -> String) -> String {
    (0..n).map(&mut f).collect::<Vec<_>>().join(",")
}

fn tree_schema(v: u64) -> String {
    let kinds = &KINDS[..(5 + v % 4) as usize];
    let choice = kinds
        .iter()
        .map(|k| format!(r##"{{"$ref":"#/$defs/{k}"}}"##))
        .collect::<Vec<_>>()
        .join(",");
    let node = r##"{"$ref":"#/$defs/node"}"##;
    let defs = kinds
        .iter()
        .map(|&k| {
            let (props, need) = match k {
                "literal" => (
                    format!(r#""value":{{"type":["integer","string"],"maximum":{},"maxLength":40}}"#, 100_000 + v),
                    r#","value""#,
                ),
                "name" => (r#""id":{"type":"string","pattern":"^[a-z_][a-z0-9_]*$"}"#.into(), r#","id""#),
                "call" => (
                    format!(r#""callee":{{"type":"string","minLength":1}},"args":{{"type":"array","items":{node},"maxItems":6}}"#),
                    r#","callee","args""#,
                ),
                "block" => (
                    format!(r#""label":{{"type":["string","null"]}},"body":{{"type":"array","items":{node},"minItems":1}}"#),
                    r#","body""#,
                ),
                "unary" => (
                    format!(r#""op":{{"enum":["-","!","~"]}},"arg":{node}"#),
                    r#","op","arg""#,
                ),
                "binary" => (
                    format!(r#""op":{{"enum":["+","-","*","/","<","=="]}},"left":{node},"right":{node}"#),
                    r#","op","left","right""#,
                ),
                "index" => (format!(r#""base":{node},"at":{node}"#), r#","base","at""#),
                _ => (
                    format!(r#""id":{{"type":"string"}},"mut":{{"type":"boolean"}},"value":{node}"#),
                    r#","id","value""#,
                ),
            };
            format!(
                r#""{k}":{{"type":"object","required":["kind"{need}],"additionalProperties":false,"properties":{{"kind":{{"const":"{k}"}},{props}}}}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r##"{{"$schema":"https://json-schema.org/draft/2020-12/schema","$ref":"#/$defs/node","$defs":{{"node":{{"oneOf":[{choice}]}},{defs}}}}}"##
    )
}

fn leaf(r: &mut Rng) -> String {
    match r.below(3) {
        0 => format!(r#"{{"kind":"literal","value":{}}}"#, r.below(100_000)),
        1 => format!(
            r#"{{"kind":"literal","value":"{} {}"}}"#,
            r.word(),
            r.word()
        ),
        _ => format!(r#"{{"kind":"name","id":"{}_{}"}}"#, r.word(), r.below(100)),
    }
}

fn tree(r: &mut Rng, v: u64, bad: Option<u64>) -> String {
    let mut at = match bad.map(|b| b % 5) {
        None => leaf(r),
        Some(0) => r#"{"kind":"literal","value":true}"#.into(),
        Some(1) => r#"{"kind":"name","id":"9lives"}"#.into(),
        Some(2) => r#"{"kind":"literal"}"#.into(),
        Some(3) => r#"{"kind":"lambda","value":1}"#.into(),
        _ => r#"{"kind":"name","id":"ok","type":"int"}"#.into(),
    };
    for _ in 0..3 + r.below(8) {
        let kind = KINDS[(2 + r.below(3 + v % 4)) as usize];
        at = match kind {
            "call" => format!(
                r#"{{"kind":"call","callee":"{}","args":[{},{at},{}]}}"#,
                r.word(),
                leaf(r),
                leaf(r)
            ),
            "block" => {
                let label = if r.below(2) == 0 {
                    "null".into()
                } else {
                    format!(r#""{}""#, r.word())
                };
                format!(
                    r#"{{"kind":"block","label":{label},"body":[{},{},{at}]}}"#,
                    leaf(r),
                    leaf(r)
                )
            }
            "unary" => format!(r#"{{"kind":"unary","op":"-","arg":{at}}}"#),
            "binary" => format!(
                r#"{{"kind":"binary","op":"+","left":{at},"right":{}}}"#,
                leaf(r)
            ),
            "index" => format!(r#"{{"kind":"index","base":{at},"at":{}}}"#, leaf(r)),
            _ => format!(
                r#"{{"kind":"let","id":"{}","mut":true,"value":{at}}}"#,
                r.word()
            ),
        };
    }
    at
}

fn config_schema(v: u64) -> String {
    format!(
        r##"{{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","required":["service","region","mode","hosts","env"],"additionalProperties":false,"allOf":[{{"anyOf":[{{"properties":{{"mode":{{"const":"single"}},"replicas":{{"const":1}}}}}},{{"required":["replicas"],"properties":{{"mode":{{"const":"cluster"}}}}}}]}},{{"anyOf":[{{"not":{{"required":["tls_cert"]}}}},{{"required":["tls_key"]}}]}}],"properties":{{"service":{{"type":"string","pattern":"^[a-z][a-z0-9-]*$","maxLength":40}},"region":{{"enum":["eu-west","eu-north","us-east","ap-south"]}},"mode":{{"enum":["single","cluster"]}},"replicas":{{"type":"integer","minimum":1,"maximum":{}}},"hosts":{{"type":"array","minItems":1,"maxItems":64,"items":{{"$ref":"#/$defs/host"}}}},"tls_cert":{{"type":"string"}},"tls_key":{{"type":"string"}},"limits":{{"type":"object","additionalProperties":false,"properties":{{"cpu":{{"type":"number","exclusiveMinimum":0,"maximum":64}},"memory_mb":{{"type":"integer","minimum":64}}}}}},"labels":{{"type":"object","additionalProperties":{{"type":"string","maxLength":63}}}},"env":{{"type":"object","additionalProperties":{{"type":["string","number","boolean"],"maxLength":64}}}}}},"$defs":{{"host":{{"type":"string","minLength":3,"maxLength":253,"pattern":"^[a-z0-9-]+([.][a-z0-9-]+)*$"}}}}}}"##,
        16 + v
    )
}

fn config(r: &mut Rng, v: u64, bad: Option<u64>) -> String {
    let flaw = bad.map_or(99, |b| b % 7);
    let cluster = flaw == 0 || r.below(2) == 0;
    let mut out = format!(
        r#"{{"service":"{}-{}","region":"{}","mode":"{}""#,
        r.word(),
        r.below(1000),
        ["eu-west", "eu-north", "us-east", "ap-south"][r.below(4) as usize],
        if cluster { "cluster" } else { "single" },
    );
    match flaw {
        0 => {}
        1 => out += &format!(r#","replicas":{}"#, 17 + v),
        _ if cluster => out += &format!(r#","replicas":{}"#, 1 + r.below(16 + v)),
        _ => out += r#","replicas":1"#,
    }
    let n = 4 + r.below(8);
    let hosts = join(n, |i| {
        let dot = if flaw == 2 && i == n - 1 { ".." } else { "." };
        format!(r#""node-{i}{dot}internal.example""#)
    });
    out += &format!(
        r#","hosts":[{hosts}],"limits":{{"cpu":{}.{},"memory_mb":{}}}"#,
        if flaw == 3 { 64 } else { r.below(64) },
        1 + r.below(99),
        64 * (1 + r.below(256))
    );
    if flaw == 4 || r.below(3) == 0 {
        out += r#","tls_cert":"/etc/tls/cert.pem""#;
        if flaw != 4 {
            out += r#","tls_key":"/etc/tls/key.pem""#;
        }
    }
    let labels = join(4 + r.below(8), |i| {
        format!(r#""{}.{i}":"{} {}""#, r.word(), r.word(), r.below(10_000))
    });
    let last = if flaw == 5 { r#","owner":7"# } else { "" };
    out += &format!(r#","labels":{{{labels}{last}}}"#);
    let env = join(8 + r.below(8), |i| {
        let value = match r.below(4) {
            0 => "true".into(),
            1 => r.below(65_536).to_string(),
            _ => format!(r#""{} {}""#, r.word(), r.next()),
        };
        format!(r#""{}_{i}":{value}"#, r.word().to_uppercase())
    });
    out += &format!(r#","env":{{{env}}}"#);
    if flaw == 6 {
        out += r#","replica_count":3"#;
    }
    out + "}"
}

fn orders_schema(v: u64) -> String {
    format!(
        r##"{{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"array","items":{{"$ref":"#/$defs/order"}},"$defs":{{"order":{{"type":"object","required":["id","customer","status","total","lines"],"additionalProperties":false,"properties":{{"id":{{"type":"integer","minimum":1}},"customer":{{"$ref":"#/$defs/customer"}},"status":{{"enum":["open","paid","packed","shipped","cancelled"]}},"total":{{"type":"number","minimum":0}},"note":{{"type":["string","null"],"maxLength":200}},"lines":{{"type":"array","minItems":1,"maxItems":{},"items":{{"$ref":"#/$defs/line"}}}}}}}},"customer":{{"type":"object","required":["name","email"],"properties":{{"name":{{"type":"string","minLength":1,"maxLength":80}},"email":{{"type":"string","maxLength":254}},"vip":{{"type":"boolean"}}}}}},"line":{{"type":"object","required":["sku","qty","price"],"additionalProperties":false,"properties":{{"sku":{{"type":"string","minLength":3,"maxLength":16}},"qty":{{"type":"integer","minimum":1,"maximum":1000}},"price":{{"type":"number","exclusiveMinimum":0}}}}}}}}}}"##,
        6 + v
    )
}

fn orders(r: &mut Rng, v: u64, bad: Option<u64>) -> String {
    let count = 4 + r.below(3);
    let rows = join(count, |i| {
        let flaw = if i == count - 1 {
            bad.map_or(99, |b| b % 6)
        } else {
            99
        };
        let n = 1 + r.below(6 + v);
        let lines = join(n, |j| {
            let last = j == n - 1;
            format!(
                r#"{{"sku":"SKU-{:06}","qty":{},"price":{}.{:02}{}}}"#,
                r.below(1_000_000),
                if flaw == 0 && last {
                    "0".into()
                } else if flaw == 1 && last {
                    "2.5".into()
                } else {
                    (1 + r.below(100)).to_string()
                },
                r.below(200),
                1 + r.below(99),
                if flaw == 2 && last { r#","tax":1"# } else { "" }
            )
        });
        let email = if flaw == 3 {
            String::new()
        } else {
            format!(r#","email":"{}{i}@example.com""#, r.word())
        };
        let note = match r.below(3) {
            0 => String::new(),
            1 => r#","note":null"#.into(),
            _ => format!(r#","note":"{} {} {}""#, r.word(), r.word(), r.word()),
        };
        format!(
            r#"{{"id":{},"customer":{{"name":"{} {}"{email},"vip":{}}},"status":"{}","total":{}.{:02}{note},"lines":[{}]}}"#,
            1 + r.below(1 << 40),
            r.word(),
            r.word(),
            r.below(5) == 0,
            if flaw == 4 {
                "lost"
            } else {
                ["open", "paid", "packed", "shipped"][r.below(4) as usize]
            },
            r.below(5000),
            r.below(100),
            if flaw == 5 { "" } else { &lines }
        )
    });
    format!("[{rows}]")
}

fn readings_schema(v: u64) -> String {
    format!(
        r##"{{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","required":["device","unit","span","samples"],"properties":{{"device":{{"type":"string","minLength":1}},"unit":{{"enum":["celsius","kelvin","pascal"]}},"span":{{"type":"array","prefixItems":[{{"type":"integer","minimum":0}},{{"type":"integer","minimum":0}}],"items":false,"minItems":2}},"samples":{{"type":"array","maxItems":512,"items":{{"type":"number","minimum":-273.15,"maximum":{}}}}},"peak":{{"anyOf":[{{"type":"null"}},{{"type":"number"}}]}}}}}}"##,
        1_000_000 + v
    )
}

fn readings(r: &mut Rng, v: u64, bad: Option<u64>) -> String {
    let flaw = bad.map_or(99, |b| b % 5);
    let n = 128 + r.below(128);
    let samples = join(n, |i| match (i == n - 1, flaw) {
        (true, 0) => "-273.151".into(),
        (true, 1) => format!("{}.5", 1_000_000 + v),
        (true, 2) => r#""21.5""#.into(),
        _ if r.below(5) == 0 => (r.below(100_000) as i64 - 200).to_string(),
        _ => format!("{}.{:03}", r.below(5200) as i64 - 200, r.below(1000)),
    });
    let start = r.below(1 << 40);
    format!(
        r#"{{"device":"{}-{}","unit":"celsius","span":[{start},{}{}],"samples":[{samples}],"peak":{}}}"#,
        r.word(),
        r.below(1000),
        start + n,
        if flaw == 3 { ",0" } else { "" },
        if flaw == 4 {
            r#""high""#.into()
        } else if r.below(4) == 0 {
            "null".into()
        } else {
            format!("{}.5", r.below(9000))
        }
    )
}

pub fn generate() {
    let mut r = Rng(0x4a53_5332);
    for family in FAMILIES {
        let (schema, doc): (fn(u64) -> String, fn(&mut Rng, u64, Option<u64>) -> String) =
            match family {
                "tree" => (tree_schema, tree),
                "config" => (config_schema, config),
                "orders" => (orders_schema, orders),
                _ => (readings_schema, readings),
            };
        let schemas = join(VARIANTS, schema);
        let valid = join(VARIANTS, |v| {
            format!("[{}]", join(VALID, |_| doc(&mut r, v, None)))
        });
        let invalid = join(VARIANTS, |v| {
            format!("[{}]", join(INVALID, |b| doc(&mut r, v, Some(b))))
        });
        fs::write(
            format!("{family}.json"),
            format!(r#"{{"schemas":[{schemas}],"valid":[{valid}],"invalid":[{invalid}]}}"#),
        )
        .unwrap();
    }
}
