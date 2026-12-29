use serde_json::{Value, json};
use std::fs;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

fn schema(i: usize) -> Value {
    let (tag, edge) = names(i);
    let mut doc = json!({
        "$schema":"https://json-schema.org/draft/2020-12/schema",
        "$defs": {
            "id": {"type":"integer","minimum":i,"maximum":1000000},
            "key": {"type":"string","pattern":"^[a-z][a-z0-9]+$","maxLength":24},
            "settings": {
                "type":"object", "properties":{"enabled":{"type":"boolean"},"limit":{"$ref":"#/$defs/id"}},
                "dependentRequired":{"limit":["enabled"]},
                "patternProperties":{"^x-":{"$ref":"#/$defs/key"}},
                "unevaluatedProperties":false
            }
        },
        "type":"object", "required":["kind","id"],
        "properties":{
            "kind":{"enum":[tag,"leaf"]}, "id":{"$ref":"#/$defs/id"},
            (edge):{"$ref":"#"},
            "name":{"$ref":"#/$defs/key"},
            "tags":{"type":"array","uniqueItems":true,"items":{"$ref":"#/$defs/key"}},
            "settings":{"$ref":"#/$defs/settings"},
            "version":{"const":i}, "uri":{"type":"string","format":"uri"}
        },
        "oneOf":[
            {"properties":{"kind":{"const":tag}},"required":[edge]},
            {"properties":{"kind":{"const":"leaf"}},"not":{"required":[edge]}}
        ],
        "unevaluatedProperties":false
    });
    if i % 4 == 1 {
        doc["$dynamicAnchor"] = json!("node");
        doc["properties"][edge] = json!({"$dynamicRef":"#node"});
    }
    if i % 4 == 2 {
        doc["allOf"] = json!([{"if":{"required":["name"]},"then":{"required":["tags"]},"else":{"required":["version"]}}]);
    }
    if i % 4 == 3 {
        doc["anyOf"] = json!([{"required":["settings"]},{"required":["uri"]}]);
        doc["properties"]["tags"]["unevaluatedItems"] = json!(false);
    }
    doc
}

fn names(i: usize) -> (&'static str, &'static str) {
    [
        ("expr", "operand"),
        ("scope", "parent"),
        ("config", "extends"),
        ("route", "fallback"),
        ("task", "next"),
        ("section", "child"),
        ("rule", "otherwise"),
        ("stage", "input"),
    ][i / 4]
}

fn tree(i: usize, j: usize, rng: &mut SplitMix64) -> Value {
    let (tag, edge) = names(i);
    let depth = if i == 0 {
        24
    } else {
        1 + rng.next() as usize % 19
    };
    let mut child = Value::Null;
    for level in 0..depth {
        let n = rng.next() % 999900 + i as u64;
        let mut node = json!({"kind":if level == 0 {"leaf"} else {tag},"id":n,"version":i,
            "name":format!("n{n}"),"tags":["fast","local"],"settings":{"enabled":n%2==0,"limit":n,"x-env":"prod"}});
        if level == 0 && j % 2 == 1 {
            match rng.next() % 8 {
                0 => node["id"] = json!(-1),
                1 => node["kind"] = json!(tag),
                2 => node["name"] = json!("!bad"),
                3 => node["tags"] = json!(["dup", "dup"]),
                4 => node["settings"] = json!({"limit":n}),
                5 => node["settings"]["x-flag"] = json!(false),
                6 => node["extra"] = json!(n),
                _ => node["version"] = json!(i + 1),
            }
        }
        if level != 0 {
            node[edge] = child;
        }
        child = node;
    }
    child
}

pub fn generate() {
    let mut rng = SplitMix64(0x4a535332);
    let schemas: Vec<_> = (0..32).map(schema).collect();
    let instances: Vec<Vec<_>> = (0..32)
        .map(|i| (0..256).map(|j| tree(i, j, &mut rng)).collect())
        .collect();
    fs::write("schemas.json", serde_json::to_vec(&schemas).unwrap()).unwrap();
    fs::write("instances.json", serde_json::to_vec(&instances).unwrap()).unwrap();
    let mut depth = Value::Null;
    for _ in 0..48 {
        depth = json!({"next":depth});
    }
    let controls = json!([
        [{"$ref":"#"},1],
        [{"$defs":{"a":{"$ref":"#/$defs/b"},"b":{"$ref":"#/$defs/a"}},"$ref":"#/$defs/a"},{}],
        [{"properties":{"next":{"$ref":"#"}}},depth],
        [{"items":true},vec![0;4096]]
    ]);
    fs::write("limits.json", serde_json::to_vec(&controls).unwrap()).unwrap();
}
