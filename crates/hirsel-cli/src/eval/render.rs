use super::{eval_program, report};
use hirsel_core_layout::show::{Memory, Node, Show, located_text};
use hirsel_core_layout::{Scalar, case_of};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const MAX_DEPTH: usize = 128;

pub(crate) fn render_json(show: &Show, base: u64, memory: &impl Memory) -> Value {
    node_json(show, show.root, base.wrapping_add(show.offset), memory, 0)
}

fn read_word(memory: &impl Memory, at: u64) -> u64 {
    let mut bytes = [0u8; 8];
    memory.read(at, &mut bytes);
    u64::from_le_bytes(bytes)
}

fn scalar_json(scalar: Scalar, at: u64, memory: &impl Memory) -> Value {
    let mut bytes = [0u8; 8];
    let size = scalar.size() as usize;
    memory.read(at, &mut bytes[..size]);
    match scalar {
        Scalar::Bool => Value::Bool(bytes[0] != 0),
        Scalar::U8 => json!(bytes[0]),
        Scalar::U16 => json!(u16::from_le_bytes(bytes[..2].try_into().unwrap())),
        Scalar::U32 => json!(u32::from_le_bytes(bytes[..4].try_into().unwrap())),
        Scalar::U64 => json!(u64::from_le_bytes(bytes)),
        Scalar::I8 => json!(bytes[0] as i8),
        Scalar::I16 => json!(i16::from_le_bytes(bytes[..2].try_into().unwrap())),
        Scalar::I32 => json!(i32::from_le_bytes(bytes[..4].try_into().unwrap())),
        Scalar::I64 => json!(i64::from_le_bytes(bytes)),
        Scalar::F32 => {
            let v = f32::from_le_bytes(bytes[..4].try_into().unwrap());
            serde_json::Number::from_f64(f64::from(v)).map_or(Value::Null, Value::Number)
        }
        Scalar::F64 => {
            let v = f64::from_le_bytes(bytes);
            serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
        }
        Scalar::Char => {
            let c = char::from_u32(u32::from_le_bytes(bytes[..4].try_into().unwrap()))
                .unwrap_or('\u{FFFD}');
            Value::String(c.to_string())
        }
    }
}

fn node_json(show: &Show, id: u32, at: u64, memory: &impl Memory, depth: usize) -> Value {
    if depth >= MAX_DEPTH {
        return Value::String("<depth>".into());
    }
    match &show.nodes[id as usize] {
        Node::Text(text) => Value::String(text.clone()),
        Node::Scalar(s) => scalar_json(*s, at, memory),
        Node::Str => {
            let len = read_word(memory, at + 8) as usize;
            let mut bytes = vec![0u8; len];
            if len != 0 {
                memory.read(read_word(memory, at), &mut bytes);
            }
            Value::String(String::from_utf8_lossy(&bytes).into_owned())
        }
        Node::Located => located_text(memory, at).map_or(Value::Null, Value::String),
        Node::List { element, stride } => {
            let data = read_word(memory, at);
            let len = read_word(memory, at + 8);
            let mut out = Vec::with_capacity(len.min(65536) as usize);
            for i in 0..len {
                out.push(node_json(
                    show,
                    *element,
                    data + i * *stride,
                    memory,
                    depth + 1,
                ));
            }
            Value::Array(out)
        }
        Node::Array {
            element,
            stride,
            count,
        } => {
            let mut out = Vec::with_capacity((*count).min(65536) as usize);
            for i in 0..*count {
                out.push(node_json(
                    show,
                    *element,
                    at + i * *stride,
                    memory,
                    depth + 1,
                ));
            }
            Value::Array(out)
        }
        Node::Boxed(inner) => node_json(show, *inner, read_word(memory, at), memory, depth + 1),
        Node::Record { name, parts } => {
            if parts.is_empty() {
                return if name.is_empty() {
                    Value::Null
                } else {
                    Value::Object(Map::new())
                };
            }
            if parts.iter().all(|part| part.label.is_some()) {
                let mut map = Map::new();
                for part in parts {
                    let key = part.label.clone().unwrap_or_default();
                    let val = node_json(show, part.node, at + part.offset, memory, depth + 1);
                    map.insert(key, val);
                }
                Value::Object(map)
            } else {
                Value::Array(
                    parts
                        .iter()
                        .map(|part| node_json(show, part.node, at + part.offset, memory, depth + 1))
                        .collect(),
                )
            }
        }
        Node::Variant { tag, cases } => {
            let index = match tag {
                None => 0,
                Some(tag) => {
                    let mut raw = [0u8; 8];
                    let size = tag.width as usize;
                    memory.read(at + tag.offset, &mut raw[..size]);
                    let raw = u64::from_le_bytes(raw);
                    case_of(tag, raw)
                }
            };
            let Some(case) = cases.get(index as usize) else {
                return Value::String("<variant>".into());
            };
            if case.parts.is_empty() {
                return Value::String(case.name.clone());
            }
            let payload = if case.parts.iter().all(|part| part.label.is_some()) {
                let mut map = Map::new();
                for part in &case.parts {
                    let key = part.label.clone().unwrap_or_default();
                    let val = node_json(show, part.node, at + part.offset, memory, depth + 1);
                    map.insert(key, val);
                }
                Value::Object(map)
            } else if case.parts.len() == 1 {
                let part = &case.parts[0];
                node_json(show, part.node, at + part.offset, memory, depth + 1)
            } else {
                Value::Array(
                    case.parts
                        .iter()
                        .map(|part| node_json(show, part.node, at + part.offset, memory, depth + 1))
                        .collect(),
                )
            };
            let mut obj = Map::new();
            obj.insert(case.name.clone(), payload);
            Value::Object(obj)
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct EvalDiagnostic {
    pub(crate) rule: String,
    pub(crate) message: String,
    pub(crate) file: Option<String>,
    pub(crate) line: Option<usize>,
    pub(crate) column: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OverlayDiffEntry {
    pub(crate) collection: String,
    pub(crate) kind: String,
    pub(crate) key_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) before_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) after_hex: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct EvalReceipt {
    pub(crate) status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cap: Option<String>,
    pub(crate) steps: u64,
    pub(crate) peak_bytes: u64,
    pub(crate) rows_read: u64,
    pub(crate) bytes_read: u64,
    pub(crate) exchanges: u64,
    pub(crate) check_ms: f64,
    pub(crate) eval_ms: f64,
    pub(crate) warm: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct EvalWireReply {
    pub(crate) exit_code: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) json: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) diagnostics: Vec<EvalDiagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) causes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) trace: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) diff: Vec<OverlayDiffEntry>,
    pub(crate) receipt: EvalReceipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) desk_head: Option<u64>,
}

impl EvalWireReply {
    pub(super) fn diagnostics(exit_code: i32, diagnostics: Vec<EvalDiagnostic>) -> Self {
        Self {
            exit_code,
            diagnostics,
            receipt: EvalReceipt {
                status: "diagnostics".into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub(crate) fn error_reply(exit_code: i32, message: impl Into<String>, rule: &str) -> Self {
        Self::diagnostics(
            exit_code,
            vec![EvalDiagnostic {
                rule: rule.into(),
                message: message.into(),
                ..Default::default()
            }],
        )
    }

    pub(super) fn terminal(&self, json: bool) -> Result<(String, String), String> {
        if json {
            return Ok((
                format!(
                    "{}\n",
                    serde_json::to_string(self).map_err(|e| e.to_string())?
                ),
                String::new(),
            ));
        }
        let diff: Vec<_> = self
            .diff
            .iter()
            .map(|d| {
                (
                    &d.kind,
                    &d.collection,
                    &d.key_hex,
                    &d.before_hex,
                    &d.after_hex,
                )
            })
            .collect();
        let r = &self.receipt;
        report(&(
            2u8,
            &self.diagnostics,
            &self.value,
            diff,
            &self.trace,
            &self.causes,
            &r.cap,
            r.steps,
            r.rows_read,
            r.bytes_read,
        ))
    }
}

pub(crate) fn reply_to_lsp_json(reply: &EvalWireReply) -> Value {
    let source = serde_json::to_value(reply).expect("eval reply serializes");
    let keys: Vec<_> = source.as_object().unwrap().keys().collect();
    let fields = eval_program(hirsel_core_ids::encoding::encode_fixed(&(4u8, keys)).unwrap())
        .expect("sealed eval editor projection");
    let mut result: Value = serde_json::from_slice(&fields).expect("editor fields");
    for field in result.as_object_mut().unwrap().values_mut() {
        if let Some(pointer) = field.as_str() {
            *field = source.pointer(pointer).expect("eval field").clone();
        }
    }
    result
}
