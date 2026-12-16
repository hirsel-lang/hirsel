use super::{Output, Result};
use hirsel_config_schema::{Config, Limits, pkg_v1 as cfg};
use hirsel_data::{Body, Field, Fields, Nominal, Scalar, Shape, Value, quote};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Manifests {
    pub members: BTreeSet<String>,
    inherited: BTreeMap<String, Value>,
    pub selections: BTreeSet<String>,
}

impl Manifests {
    pub fn new(root: &[u8]) -> Result<Self> {
        let doc = decode(root)?;
        let mut inherited = BTreeMap::new();
        if doc.schema.root() == "Workspace"
            && let Some(entries) = doc.value["dependencies"]["fields"][0].as_array()
        {
            for pair in entries {
                inherited.insert(
                    pair[0]
                        .as_str()
                        .ok_or("invalid dependency alias")?
                        .to_owned(),
                    pair[1].clone(),
                );
            }
        }
        Ok(Self {
            members: BTreeSet::new(),
            inherited,
            selections: BTreeSet::new(),
        })
    }

    pub fn manifest(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        let doc = decode(bytes)?;
        let mut value = doc.value;
        let mut package = &mut value;
        if doc.schema.root() == "Workspace" {
            value["members"] = serde_json::json!(
                self.members
                    .iter()
                    .filter(|s| s.as_str() != ".")
                    .collect::<Vec<_>>()
            );
            value["dependencies"] = none();
            value["charge"] = none();
            if !self.members.contains(".") {
                value["root_package"] = none();
            }
            if value["selections"]["case"] == "Some" {
                let selections = value["selections"]["fields"][0]
                    .as_array_mut()
                    .ok_or("invalid selections")?;
                selections.retain(|pair| {
                    pair[0]
                        .as_str()
                        .is_some_and(|s| self.selections.contains(s))
                });
                if selections.is_empty() {
                    value["selections"] = none()
                }
            }
            if value["root_package"]["case"] != "Some" {
                return render(doc.schema, &value);
            }
            package = &mut value["root_package"]["fields"][0];
        }
        package["tests"] = none();
        if package["charge"]["case"] == "WorkspaceCharge" {
            package["charge"]["case"] = "ChargeV1".into();
        }
        for pair in package["dependencies"]
            .as_array_mut()
            .ok_or("invalid App dependencies")?
        {
            if pair[1]["case"] == "Inherit" {
                let alias = pair[0].as_str().ok_or("invalid inherited alias")?;
                pair[1] = self
                    .inherited
                    .get(alias)
                    .ok_or("missing workspace dependency")?
                    .clone();
            }
        }
        render(doc.schema, &value)
    }
}

fn none() -> Value {
    serde_json::json!({"case":"None","fields":[]})
}
fn decode(bytes: &[u8]) -> Result<hirsel_data::Document<'static>> {
    hirsel_data::decode(
        bytes,
        &[cfg::Package::schema(), cfg::Workspace::schema()],
        Limits::default(),
    )
    .map_err(|e| e.render(None, bytes))
}

fn render(schema: &hirsel_data::Descriptor, value: &Value) -> Result<Vec<u8>> {
    let index = schema
        .types()
        .iter()
        .position(|t| t.name == schema.root())
        .ok_or("missing manifest type")?;
    let text = Renderer(schema.types()).value(&Shape::Named(index), value)?;
    Ok(format!("pkg_v1.{text}").into_bytes())
}

struct Renderer<'a>(&'a [Nominal]);

impl Renderer<'_> {
    fn fields(&self, fields: &[Field], value: &Value) -> Result<String> {
        let mut parts = Vec::new();
        for field in fields {
            let item = &value[&field.name];
            if field.name == "toolchain"
                || matches!(field.shape, Shape::Option(_)) && item["case"] == "None"
            {
                continue;
            }
            let text = self.value(&field.shape, item)?;
            parts.push(format!("{}: {text}", field.name));
        }
        Ok(format!("({})", parts.join(", ")))
    }

    fn tuple(&self, fields: &[Shape], v: &Value) -> Result<String> {
        if fields.is_empty() {
            return Ok(String::new());
        }
        let parts = fields
            .iter()
            .enumerate()
            .map(|(i, f)| self.value(f, &v[i]))
            .collect::<Result<Vec<_>>>()?;
        Ok(format!("({})", parts.join(", ")))
    }

    fn value(&self, shape: &Shape, v: &Value) -> Result<String> {
        let text = || {
            v.as_str()
                .ok_or_else(|| "invalid manifest scalar".to_owned())
        };
        let seq = || {
            v.as_array()
                .ok_or_else(|| "invalid manifest sequence".to_owned())
        };
        Ok(match shape {
            Shape::Scalar(Scalar::String) => quote(text()?),
            Shape::Scalar(Scalar::Bool) => v.as_bool().ok_or("invalid boolean")?.to_string(),
            Shape::Scalar(Scalar::U64 | Scalar::I64) => text()?.to_owned(),
            Shape::Scalar(_) if v.is_number() => v.to_string(),
            Shape::Scalar(_) => return Err("unsupported App manifest scalar".into()),
            Shape::Unit => "()".into(),
            Shape::Tuple(parts) => self.tuple(parts, v)?,
            Shape::Option(inner) => match v["case"].as_str() {
                Some("Some") => format!("Some({})", self.value(inner, &v["fields"][0])?),
                Some("None") => "None".into(),
                _ => return Err("invalid manifest option".into()),
            },
            Shape::List(inner) => {
                let parts = seq()?
                    .iter()
                    .map(|x| self.value(inner, x))
                    .collect::<Result<Vec<_>>>()?;
                format!("[{}]", parts.join(", "))
            }
            Shape::Map(inner) => {
                let mut entries = BTreeMap::new();
                for pair in seq()? {
                    let key = pair[0].as_str().ok_or("invalid manifest key")?;
                    let item = self.value(inner, &pair[1])?;
                    if entries
                        .insert(Output::string(key), format!("({}, {item})", quote(key)))
                        .is_some()
                    {
                        return Err("duplicate manifest key".into());
                    }
                }
                format!("[{}]", entries.into_values().collect::<Vec<_>>().join(", "))
            }
            Shape::Named(index) => {
                let t = &self.0[*index];
                if t.name == "Locator" {
                    return Ok("Store".into());
                }
                match &t.body {
                    Body::Record(fields) => format!("{}{}", t.name, self.fields(fields, v)?),
                    Body::Sum(cases) => {
                        let case = cases
                            .iter()
                            .find(|c| v["case"] == c.name)
                            .ok_or("invalid manifest case")?;
                        let fields = match &case.fields {
                            Fields::Labelled(fields) => self.fields(fields, &v["fields"])?,
                            Fields::Positional(fields) => self.tuple(fields, &v["fields"])?,
                        };
                        format!("{}{fields}", case.name)
                    }
                }
            }
        })
    }
}
