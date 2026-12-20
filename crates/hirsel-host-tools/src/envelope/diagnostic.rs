use super::{Refusal, RefusalCode};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    Refusal,
    Resource,
    Runtime,
    Authority,
    Input,
    Transport,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnostic {
    severity: &'static str,
    kind: DiagnosticKind,
    pub code: RefusalCode,
    pub(crate) message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) field: Option<String>,
}

impl Diagnostic {
    pub fn error(kind: DiagnosticKind, code: RefusalCode, message: impl Into<String>) -> Self {
        Self {
            severity: "error",
            kind,
            code,
            message: message.into(),
            field: None,
        }
    }

    pub fn from_refusal(refusal: &Refusal) -> Self {
        let kind = match refusal.code {
            RefusalCode::FrameTooLarge
            | RefusalCode::Full
            | RefusalCode::Exhausted
            | RefusalCode::NoSpace => DiagnosticKind::Resource,
            RefusalCode::GuestFailed | RefusalCode::ExecutionFailed => DiagnosticKind::Runtime,
            RefusalCode::NeedsFlag
            | RefusalCode::Denied
            | RefusalCode::RegistryTrust
            | RefusalCode::LifecycleDenied => DiagnosticKind::Authority,
            RefusalCode::Unavailable
            | RefusalCode::ObjectStoreUnavailable
            | RefusalCode::Busy
            | RefusalCode::Held
            | RefusalCode::Interrupted
            | RefusalCode::Deadline
            | RefusalCode::Filesystem
            | RefusalCode::RegistryBusy => DiagnosticKind::Transport,
            _ => DiagnosticKind::Input,
        };
        let mut diag = Self::error(kind, refusal.code, refusal.message.clone());
        diag.field = refusal.field.clone();
        diag
    }
}
