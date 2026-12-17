use super::{eval_program, report};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReplayEventEntry {
    pub(crate) feed_id: u32,
    pub(crate) topic_hex: String,
    pub(crate) payload_hex: String,
    pub(crate) payload_bytes: usize,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) events: Vec<ReplayEventEntry>,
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
            let mut line = serde_json::to_string(self).map_err(|e| e.to_string())?;
            line.push('\n');
            return Ok((line, String::new()));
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
