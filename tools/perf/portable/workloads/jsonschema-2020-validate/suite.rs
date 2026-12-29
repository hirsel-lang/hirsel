use jsonschema::{Draft, Registry, Validator};
use referencing::{Resolver, ResourceRef, uri};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const DRAFT: Draft = Draft::Draft202012;

fn applies(compatibility: &str) -> bool {
    let mut applies = true;
    for segment in compatibility.split(',') {
        let version: u32 = segment.trim_start_matches(['<', '=']).parse().unwrap();
        applies = if segment.starts_with("<=") {
            2020 <= version
        } else if segment.starts_with('=') {
            2020 == version
        } else {
            2020 >= version
        };
        if version >= 2020 {
            break;
        }
    }
    applies
}

// The runtime has no network resolver. Link the suite's resource graph to local
// JSON Pointers, specializing recursive targets by their dynamic scope. This
// step sees schemas only. Check both the raw and linked graphs with the peer.
#[derive(Default)]
struct Linker {
    ids: BTreeMap<String, usize>,
    defs: Vec<Value>,
    validation: bool,
}
impl Linker {
    fn link(&mut self, schema: &Value, scope: &Resolver<'_>, draft: Draft) -> Value {
        if schema.is_boolean() {
            return schema.clone();
        }
        let mut out = json!({});
        for (k, v) in schema.as_object().unwrap() {
            let mut child = |s: &Value| {
                let sub = scope.descend_into(ResourceRef::new(s, draft)).unwrap();
                self.link(s, &sub, draft)
            };
            match k.as_str() {
                "$ref" | "$dynamicRef" => {
                    let reference = v.as_str().unwrap();
                    let target = if k == "$ref" {
                        scope.lookup(reference)
                    } else {
                        scope.lookup_dynamic_ref(reference)
                    }
                    .unwrap();
                    let (value, next, version) = target.into_inner();
                    let stack = next.dynamic_scope();
                    let mut scopes = vec![];
                    for uri in stack.iter().collect::<Vec<_>>().into_iter().rev() {
                        if !scopes.contains(&uri) {
                            scopes.push(uri);
                        }
                    }
                    let key = format!("{} {:?} {}", next.base_uri(), scopes, value);
                    let index = if let Some(&known) = self.ids.get(&key) {
                        known
                    } else {
                        let id = self.defs.len();
                        assert!(id < 1000, "unbounded reference expansion");
                        self.ids.insert(key, id);
                        self.defs.push(Value::Null);
                        self.defs[id] = self.link(value, &next, version);
                        id
                    };
                    out["$ref"] = json!(format!("#/$defs/{index}"));
                }
                "dependencies" => {
                    for (key, dep) in v.as_object().unwrap() {
                        if dep.is_array() {
                            out["dependentRequired"][key] = dep.clone();
                        } else {
                            out["dependentSchemas"][key] = child(dep);
                        }
                    }
                }
                "properties" | "patternProperties" | "dependentSchemas" => {
                    out[k] = Value::Object(
                        v.as_object()
                            .unwrap()
                            .iter()
                            .map(|(key, s)| (key.clone(), child(s)))
                            .collect(),
                    );
                }
                "allOf" | "anyOf" | "oneOf" | "prefixItems" => {
                    if k != "prefixItems" || draft == DRAFT {
                        out[k] = Value::Array(v.as_array().unwrap().iter().map(child).collect());
                    }
                }
                "items"
                | "additionalProperties"
                | "not"
                | "if"
                | "then"
                | "else"
                | "contains"
                | "propertyNames"
                | "unevaluatedItems"
                | "unevaluatedProperties" => out[k] = child(v),
                "type" | "const" | "enum" | "minimum" | "maximum" | "exclusiveMinimum"
                | "exclusiveMaximum" | "minLength" | "maxLength" | "pattern" | "minItems"
                | "maxItems" | "uniqueItems" | "multipleOf" | "minContains" | "maxContains"
                | "required" | "dependentRequired" | "minProperties" | "maxProperties"
                    if self.validation =>
                {
                    out[k] = v.clone()
                }
                "format" => out[k] = v.clone(),
                _ => {}
            }
        }
        out
    }
}

fn group(case: &Value, name: &str, differences: &mut [usize; 2]) -> Value {
    let schema = &case["schema"];
    let mut registry = Registry::new().draft(DRAFT);
    if let Some(external) = case["externalSchemas"].as_object() {
        for (url, doc) in external {
            registry = registry.add(url, doc).unwrap();
        }
    }
    let external = registry.prepare().unwrap();
    let validator = Validator::options()
        .with_registry(&external)
        .build(schema)
        .unwrap_or_else(|e| panic!("{name} failed to compile: {e}"));
    let base = schema["$id"].as_str().unwrap_or("json-schema:///");
    let resources = external.add(base, schema).unwrap().prepare().unwrap();
    let scope = resources.resolver(uri::from_str(base).unwrap());
    let dialect = schema["$schema"].as_str().unwrap_or("");
    let vocab = &case["externalSchemas"][dialect]["$vocabulary"];
    let mut linker = Linker {
        validation: vocab.is_null()
            || vocab
                .get("https://json-schema.org/draft/2020-12/vocab/validation")
                .is_some(),
        ..Default::default()
    };
    let mut linked = linker.link(schema, &scope, DRAFT);
    for (index, definition) in linker.defs.into_iter().enumerate() {
        linked["$defs"][index.to_string()] = definition;
    }
    let assert_format = vocab
        .get("https://json-schema.org/draft/2020-12/vocab/format-assertion")
        .is_some();
    let local = Validator::options()
        .with_draft(DRAFT)
        .should_validate_formats(assert_format)
        .build(&linked)
        .unwrap();
    let tagged = case["tags"]
        .as_array()
        .is_some_and(|tags| tags.iter().any(|tag| tag == "format-assertion"));
    let mut tests = vec![];
    for t in case["tests"].as_array().unwrap() {
        let data = &t["data"];
        let valid = validator.is_valid(data);
        assert_eq!(validator.validate(data).is_ok(), valid, "{name} validate");
        assert_eq!(
            local.is_valid(data),
            valid,
            "{name} linked {linked} on {data}"
        );
        if t["valid"] != valid {
            // Compare all cases to the pinned peer. Account for the exact places
            // where the suite asks for a different dialect or format mode.
            if tagged && valid && !assert_format {
                differences[0] += 1;
            } else if matches!(
                name,
                "optional/cross-draft.json#2" | "optional/cross-draft.json#3"
            ) && !valid
            {
                differences[1] += 1;
            } else {
                panic!("{name} unexpected suite difference {t}");
            }
        }
        tests.push(json!([data, valid]));
    }
    json!({"name":name,"schema":linked,"tests":tests,"formats":assert_format})
}

pub fn generate(root: &Path) {
    let mut groups = vec![];
    let mut differences = [0; 2];
    for subdir in ["", "optional"] {
        let mut files: Vec<_> = fs::read_dir(root.join(subdir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        for path in files {
            if path.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            for (i, case) in file["tests"].as_array().unwrap().iter().enumerate() {
                if case["compatibility"].as_str().is_some_and(|s| !applies(s)) {
                    continue;
                }
                let name = format!("{}#{i}", path.strip_prefix(root).unwrap().display());
                groups.push(group(case, &name, &mut differences));
            }
        }
    }
    let count: usize = groups
        .iter()
        .map(|g| g["tests"].as_array().unwrap().len())
        .sum();
    assert_eq!(differences, [493, 2], "format and cross-draft differences");
    assert_eq!((groups.len(), count), (493, 2288));
    eprintln!("{} groups, {} draft 2020-12 tests", groups.len(), count);
    fs::write("suite.json", serde_json::to_vec(&groups).unwrap()).unwrap();
}
