use hirsel_data::{Body, Descriptor, Field, Fields, Scalar, Shape};
use std::{collections::BTreeSet, env, fmt::Write, fs, path::PathBuf};

#[path = "src/rules.rs"]
#[allow(dead_code)]
mod rules;
use rules::{MODULES, Sources};

fn main() {
    println!("cargo:rerun-if-changed=schemas");
    println!("cargo:rerun-if-changed=rules");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let base = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("schemas");
    for path in [
        rules::LOCK_SCHEMA,
        "../../../core/programs/platform/host-settings.hirsel",
        "../../../core/programs/runner/edge-policy-schema.hirsel",
        "../../../core/programs/registry_policy/policy-schema.hirsel",
    ] {
        println!("cargo:rerun-if-changed={}", base.join(path).display());
    }
    let mut out = String::new();
    let mut entries = String::new();
    let mut catalog = Vec::new();
    let mut shipped: BTreeSet<String> = fs::read_dir(base.join("../rules"))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    for &(module, roots, with_grants) in MODULES {
        let files = Sources::read(&base, module, with_grants).unwrap();
        let source = files.joined(true);
        writeln!(out, "pub mod {module} {{use super::*;").unwrap();
        if matches!(module, "host_v1" | "registry") {
            use hirsel_core_syntax::{NodeKind, ParseMode, Symbols, parse};
            let parsed = parse(&source, ParseMode::Source, &mut Symbols::default());
            assert!(
                parsed.diagnostics.is_empty(),
                "{module}: {:?}",
                parsed.diagnostics
            );
            assert!(
                parsed.resource_refusal.is_none(),
                "{module}: {:?}",
                parsed.resource_refusal
            );
            for item in parsed.syntax.items() {
                let tree = item.tree;
                if tree.node(item.root).kind != NodeKind::Constant {
                    continue;
                }
                let [visibility, ty, value] = tree.children(item.root) else {
                    continue;
                };
                if tree.node(*visibility).kind != NodeKind::Public {
                    continue;
                }
                let word = |id| tree.token_text(&source, tree.node(id).token.unwrap());
                let name = word(item.root);
                assert_eq!(word(*ty), "u64", "{module}.{name}");
                assert_eq!(tree.node(*value).kind, NodeKind::Literal, "{module}.{name}");
                writeln!(
                    out,
                    "pub const {name}: u64 = {};",
                    word(*value).parse::<u64>().unwrap()
                )
                .unwrap();
            }
        }
        let mut seen = BTreeSet::new();
        for &name in roots {
            catalog.push(format!("<{module}::{name} as Config>::schema()"));
            let schema = Descriptor::lower(module, &source, name).unwrap_or_else(|e| {
                panic!("{module}.{name}: {}", e.render(None, source.as_bytes()))
            });
            let schema = if (module, name) == ("user_v1", "Config") {
                schema.with_empty_list_default("git_auth").unwrap()
            } else {
                schema
            };
            let file = format!("{module}.{name}.json");
            let load = if schema.hooked().is_some() {
                let name = format!("{module}.{name}.witness");
                let path = base.join("../rules").join(&name);
                let witness = files
                    .witness(&schema, &path, hirsel_core_syntax::syntax_digest)
                    .unwrap_or_else(|e| panic!("{e}"));
                shipped.remove(&name);
                fs::write(dir.join(&name), witness).unwrap();
                format!(
                    "Descriptor::validated(include_bytes!(concat!(env!(\"OUT_DIR\"),\"/{name}\")))"
                )
            } else {
                fs::write(dir.join(&file), schema.bytes()).unwrap();
                format!(
                    "Descriptor::embedded(include_bytes!(concat!(env!(\"OUT_DIR\"),\"/{file}\")),{:?})",
                    schema.digest()
                )
            };
            for nominal in schema.types() {
                if !seen.insert(nominal.name.clone()) {
                    continue;
                }
                let n = &nominal.name;
                if (module, name) == ("pkg_v1", "EdgePolicy") {
                    writeln!(out, "#[derive(serde::Serialize)]").unwrap();
                }
                match &nominal.body {
                    Body::Record(fields) => {
                        let decl = field_decls(&schema, fields, true);
                        let values = field_values(&schema, fields);
                        writeln!(out,"#[derive(Clone,Debug,PartialEq)] pub struct {n} {{{decl}}}
                            impl {n} {{pub(super) fn project(v:&Value)->Option<Self>{{ Some(Self{{{values}}}) }} }}").unwrap()
                    }
                    Body::Sum(cases) => {
                        let mut decl = String::new();
                        let mut arms = String::new();
                        for case in cases {
                            let c = &case.name;
                            let (d, v) = match &case.fields {
                                Fields::Positional(types) if types.is_empty() => {
                                    (String::new(), String::new())
                                }
                                Fields::Positional(types) => {
                                    let decl = types
                                        .iter()
                                        .map(|t| rust_type(&schema, t))
                                        .collect::<Vec<_>>()
                                        .join(",");
                                    let vals = types
                                        .iter()
                                        .enumerate()
                                        .map(|(i, t)| {
                                            format!(
                                                "{}?",
                                                project(&schema, t, &format!("p.get({i})?"))
                                            )
                                        })
                                        .collect::<Vec<_>>()
                                        .join(",");
                                    (format!("({decl})"), format!("({vals})"))
                                }
                                Fields::Labelled(fields) => (
                                    format!("{{{}}}", field_decls(&schema, fields, false)),
                                    format!("{{{}}}", field_values(&schema, fields)),
                                ),
                            };
                            writeln!(decl, "{c}{d},").unwrap();
                            writeln!(arms, "{c:?}=>Self::{c}{v},").unwrap();
                        }
                        writeln!(out,"#[derive(Clone,Debug,PartialEq)] pub enum {n} {{{decl}}}
                            impl {n} {{fn project(v:&Value)->Option<Self>{{ let v_case=v.get(\"case\")?.as_str()?; let p=v.get(\"fields\")?; let v=p;
                            let _=v; Some(match v_case {{ {arms} _=>return None }}) }} }}").unwrap();
                    }
                }
            }
            writeln!(
                out,
                "impl crate::Config for {name} {{
                fn schema()->&'static Descriptor {{
                    static S:std::sync::OnceLock<Descriptor>=std::sync::OnceLock::new();
                    S.get_or_init(||{load}.unwrap())
                }}
                fn from_value(v:&Value)->Option<Self>{{Self::project(v)}}
            }}"
            )
            .unwrap();
            writeln!(
                entries,
                "\"{module}.{name}\"=>Some(<{module}::{name} as Config>::schema()),"
            )
            .unwrap();
        }
        out.push_str("}\n");
    }
    writeln!(
        out,
        "pub fn schema(root:&str)->Option<&'static Descriptor>{{match root{{{entries}_=>None}}}}"
    )
    .unwrap();
    writeln!(
        out,
        "pub fn catalog() -> Vec<&'static Descriptor> {{ vec![{}] }}",
        catalog.join(",")
    )
    .unwrap();
    if let Some(orphan) = shipped.first() {
        panic!(
            "rules/{orphan} belongs to no hooked built-in root; delete it and run `hirsel builtin-rules`"
        );
    }
    fs::write(dir.join("schemas.rs"), out).unwrap();
}

fn field_decls(schema: &Descriptor, fields: &[Field], public: bool) -> String {
    fields
        .iter()
        .map(|f| {
            format!(
                "{} r#{}:{},",
                if public { "pub" } else { "" },
                f.name,
                rust_type(schema, &f.shape)
            )
        })
        .collect()
}
fn field_values(schema: &Descriptor, fields: &[Field]) -> String {
    fields
        .iter()
        .map(|f| {
            format!(
                "r#{}:{}?,",
                f.name,
                project(schema, &f.shape, &format!("v.get({:?})?", f.name))
            )
        })
        .collect()
}
fn rust_type(s: &Descriptor, t: &Shape) -> String {
    match t {
        Shape::Scalar(Scalar::Bytes) => "Vec<u8>".into(),
        Shape::Scalar(n) => n.name().into(),
        Shape::Unit => "()".into(),
        Shape::Named(i) => s.types()[*i].name.clone(),
        Shape::List(v) => format!("Vec<{}>", rust_type(s, v)),
        Shape::Map(v) => format!("Vec<(String,{})>", rust_type(s, v)),
        Shape::Option(v) => format!("Option<{}>", rust_type(s, v)),
        Shape::Tuple(ts) => format!(
            "({})",
            ts.iter()
                .map(|t| format!("{},", rust_type(s, t)))
                .collect::<String>()
        ),
    }
}
fn project(s: &Descriptor, t: &Shape, v: &str) -> String {
    match t {
        Shape::Scalar(Scalar::U64 | Scalar::I64 | Scalar::F32 | Scalar::F64) => {
            format!("{v}.as_str()?.parse().ok()")
        }
        Shape::Scalar(Scalar::String) => format!("{v}.as_str().map(str::to_owned)"),
        Shape::Scalar(Scalar::Bytes) => format!("sequence({v},|x|x.as_u64()?.try_into().ok())"),
        Shape::Scalar(Scalar::Bool) => format!("{v}.as_bool()"),
        Shape::Scalar(Scalar::Char) => format!("{v}.as_str()?.chars().next()"),
        Shape::Scalar(Scalar::U8 | Scalar::U16 | Scalar::U32) => {
            format!("{v}.as_u64()?.try_into().ok()")
        }
        Shape::Scalar(_) => format!("{v}.as_i64()?.try_into().ok()"),
        Shape::Unit => format!("{v}.is_null().then_some(())"),
        Shape::Named(i) => format!("{}::project({v})", s.types()[*i].name),
        Shape::List(k) | Shape::Map(k) | Shape::Option(k) => {
            let f = match t {
                Shape::List(_) => "sequence",
                Shape::Map(_) => "pairs",
                _ => "optional",
            };
            format!("{f}({v},|x|{})", project(s, k, "x"))
        }
        Shape::Tuple(ts) => format!(
            "Some(({}))",
            ts.iter()
                .enumerate()
                .map(|(i, t)| format!("{}?,", project(s, t, &format!("{v}.get({i})?"))))
                .collect::<String>()
        ),
    }
}
