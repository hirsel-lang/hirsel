use hirsel_cli_args as cli;
pub use hirsel_host_tools::envelope::{
    ContractMode, Diagnostic, DiagnosticKind, DiagnosticSeverity, Effect, ExitClass, NextAction,
    Outcome, Refusal, RefusalCode, RetryPolicy,
};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::fmt::{Display, Write};
use std::ops::{Deref, DerefMut};

pub struct Failure {
    pub refusal: Refusal,
    pub diagnostics: Vec<Diagnostic>,
    pub next: Vec<NextAction>,
    pub exit_override: Option<i32>,
}

impl std::fmt::Debug for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.refusal.message)
    }
}

impl std::error::Error for Failure {}

impl Failure {
    pub fn new(
        code: RefusalCode,
        exit_class: ExitClass,
        detail: impl Display,
        retry: RetryPolicy,
        field: Option<String>,
    ) -> Self {
        let refusal = Refusal::new(code, exit_class, detail.to_string(), retry, field);
        let diag = Diagnostic::from_refusal(&refusal);
        Self {
            refusal,
            diagnostics: vec![diag],
            next: Vec::new(),
            exit_override: None,
        }
    }

    pub fn with_diagnostics(refusal: Refusal, mut diagnostics: Vec<Diagnostic>) -> Self {
        if !diagnostics
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error)
        {
            diagnostics.insert(0, Diagnostic::from_refusal(&refusal));
        }
        Self {
            refusal,
            diagnostics,
            next: Vec::new(),
            exit_override: None,
        }
    }

    pub fn with_exit(mut self, exit: i32) -> Self {
        self.exit_override = Some(exit);
        self
    }

    #[cfg(test)]
    pub fn field(&self) -> Option<&str> {
        self.refusal.field.as_deref()
    }

    pub fn exit_code(&self) -> i32 {
        self.exit_override
            .unwrap_or_else(|| self.refusal.exit_class.code())
    }

    pub fn input(field: &'static str, detail: impl Display) -> Self {
        Self::new(
            RefusalCode::InvalidInput,
            ExitClass::Invalid,
            detail,
            RetryPolicy::None,
            Some(field.to_owned()),
        )
    }

    pub fn context(detail: impl Display) -> Self {
        Self::input("context", detail)
    }

    pub fn damaged(detail: impl Display) -> Self {
        Self::new(
            RefusalCode::InvalidReply,
            ExitClass::Negative,
            detail,
            RetryPolicy::None,
            None,
        )
    }

    pub fn negative(code: RefusalCode, detail: &str) -> Self {
        Self::new(code, ExitClass::Negative, detail, RetryPolicy::None, None)
    }

    pub fn blocked(code: RefusalCode, detail: &str) -> Self {
        Self::new(code, ExitClass::Blocked, detail, RetryPolicy::Read, None)
    }

    pub fn decision_required(detail: &str) -> Self {
        Self::new(
            RefusalCode::DecisionInputRequired,
            ExitClass::Blocked,
            detail,
            RetryPolicy::None,
            None,
        )
    }

    pub fn disconnected() -> Self {
        Self::blocked(RefusalCode::Unavailable, "host disconnected")
    }

    pub fn io(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        match error.kind() {
            ErrorKind::Interrupted => Self::blocked(RefusalCode::Interrupted, "observer detached"),
            ErrorKind::TimedOut => Self::blocked(RefusalCode::Deadline, "observation timed out"),
            ErrorKind::PermissionDenied => Self::authority(RefusalCode::Denied, error.to_string()),
            ErrorKind::InvalidData => Self::damaged(error),
            ErrorKind::FileTooLarge => {
                Self::negative(RefusalCode::FrameTooLarge, &error.to_string())
            }
            _ => Self::blocked(RefusalCode::Unavailable, &error.to_string()),
        }
    }

    pub fn authority(code: impl Into<RefusalCode>, detail: String) -> Self {
        let code = code.into();
        let exit_class = match code {
            RefusalCode::Conflict | RefusalCode::InvalidInput => ExitClass::Invalid,
            RefusalCode::Busy | RefusalCode::Full | RefusalCode::Exhausted => ExitClass::Blocked,
            _ => ExitClass::Negative,
        };
        let retry = if matches!(exit_class, ExitClass::Blocked) {
            RetryPolicy::Read
        } else {
            RetryPolicy::None
        };
        Self::new(code, exit_class, detail, retry, None)
    }
}

pub fn next_op_decide(operation: impl Into<String>, plan_digest: Option<String>) -> NextAction {
    let operation = operation.into();
    NextAction::OpDecide {
        argv: vec![
            "hirsel".into(),
            "op".into(),
            "decide".into(),
            operation.clone(),
        ],
        operation,
        plan_digest,
    }
}

#[derive(Clone, Debug)]
pub struct Envelope {
    pub inner: hirsel_host_tools::envelope::Envelope<Value>,
    pub text: Vec<String>,
}

impl Deref for Envelope {
    type Target = hirsel_host_tools::envelope::Envelope<Value>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Envelope {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl Envelope {
    pub fn read(command: impl Into<Cow<'static, str>>) -> Self {
        Self {
            inner: hirsel_host_tools::envelope::Envelope::read(command),
            text: Vec::new(),
        }
    }

    pub fn fail(&mut self, failure: Failure) {
        let exit = failure.exit_code();
        self.inner
            .fail_with_exit(exit, failure.refusal, failure.diagnostics);
        self.inner.next.extend(failure.next);
    }

    pub fn set_target(&mut self, value: Value) {
        self.inner.target = if value.is_null() { None } else { Some(value) };
    }

    pub fn set_operation(&mut self, value: Value) {
        self.inner.operation = if value.is_null() { None } else { Some(value) };
    }

    pub fn set_result(&mut self, value: Value) {
        self.inner.result = if value.is_null() { None } else { Some(value) };
    }

    pub fn result_mut(&mut self) -> &mut Value {
        self.inner.result.get_or_insert_with(|| json!({}))
    }

    pub fn result_ref(&self) -> &Value {
        static NULL: Value = Value::Null;
        self.inner.result.as_ref().unwrap_or(&NULL)
    }

    pub fn set_outcome(&mut self, kind: impl Into<String>, effect: Effect) {
        self.inner.outcome = Outcome::new(kind, effect);
    }

    pub fn render(&mut self, machine: bool) -> i32 {
        if machine {
            return cli::render::emit_json(&mut self.inner);
        }
        self.inner.normalize();
        cli::exits::admit(&self.inner.command, self.inner.exit);
        if let Some(error) = &self.inner.error
            && error.exit_class != ExitClass::NeedsFlag
        {
            eprintln!("hirsel: {}: {}", error.code, error.message);
        }
        hirsel_guard::output::write(false, format_args!("{}", self.human()));
        self.inner.exit
    }

    fn human(&self) -> String {
        let mut out = String::new();
        let kind = &self.inner.outcome.kind;
        let effect = self.inner.outcome.effect.as_str();
        writeln!(
            out,
            "{} {kind} (effect {effect}, exit {})",
            self.inner.command, self.inner.exit
        )
        .unwrap();
        let result = self.result_ref();
        if let Some(phase) = &self.inner.outcome.phase
            && result.get("phase").and_then(Value::as_str) != Some(phase.as_str())
        {
            writeln!(out, "phase {}", terminal_text(phase)).unwrap();
        }
        if let Some(target) = &self.inner.target {
            write_field(&mut out, "target", target);
        }
        if let Some(operation) = &self.inner.operation {
            write_field(&mut out, "operation", operation);
        }
        if let Some(error) = &self.inner.error {
            if matches!(error.exit_class, ExitClass::NeedsFlag) {
                writeln!(out, "consent {}", terminal_text(&error.message)).unwrap();
            }
            if let Some(field) = &error.field {
                writeln!(out, "field {field}").unwrap();
            }
            match error.retry {
                RetryPolicy::None => {}
                RetryPolicy::Read => writeln!(out, "retry read").unwrap(),
                RetryPolicy::After { after_seconds } => {
                    writeln!(out, "retry after {after_seconds}s").unwrap()
                }
            }
        }
        if let Some(fields) = result.as_object() {
            for (name, value) in fields {
                write_field(&mut out, name, value);
            }
        } else {
            write_field(&mut out, "result", result);
        }
        for line in &self.text {
            writeln!(out, "{line}").unwrap();
        }
        for action in &self.inner.next {
            match action {
                NextAction::OpDecide {
                    operation, argv, ..
                } => {
                    if operation == "@RECEIPT.json" {
                        writeln!(out, "Save the plan with --plan --json before deciding.").unwrap();
                    }
                    writeln!(out, "next {}", shell_words(argv)).unwrap();
                }
                NextAction::Argv { argv, .. }
                | NextAction::Fix { argv, .. }
                | NextAction::Explain { argv, .. } => {
                    writeln!(out, "next {}", shell_words(argv)).unwrap();
                }
                NextAction::Edit { fix, .. } => {
                    for edit in &fix.edits {
                        let at = edit.line.map_or_else(
                            || format!("bytes {}..{}", edit.span.start, edit.span.end),
                            |line| format!("{line}:{}", edit.column.unwrap_or(1)),
                        );
                        let change = if edit.old.is_empty() {
                            format!("insert {}", terminal_text(&edit.text))
                        } else {
                            format!(
                                "replace {} with {}",
                                terminal_text(&edit.old),
                                terminal_text(&edit.text)
                            )
                        };
                        writeln!(
                            out,
                            "next edit {}:{at}: {change}",
                            terminal_text(&edit.module)
                        )
                        .unwrap();
                    }
                }
            }
        }
        out
    }
}

fn shell_words(argv: &[String]) -> String {
    let words: Vec<String> = argv
        .iter()
        .map(|word| {
            let plain = !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@,+%^".contains(&b));
            if plain {
                word.clone()
            } else {
                format!("'{}'", word.replace('\'', "'\\''"))
            }
        })
        .collect();
    terminal_text(&words.join(" "))
}

fn terminal_text(value: &str) -> String {
    if value.chars().any(char::is_control) {
        format!("{value:?}")
    } else {
        value.to_owned()
    }
}

fn leaf(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(terminal_text(value)),
        Value::Bool(value) => Some(value.to_string()),
        Value::Number(value) => Some(value.to_string()),
        Value::Array(values) if !values.is_empty() => {
            let parts = values.iter().map(leaf).collect::<Option<Vec<_>>>()?;
            Some(parts.join(", "))
        }
        _ => None,
    }
}

fn row_text(value: &Value) -> String {
    value.as_object().map_or_else(
        || leaf(value).unwrap_or_default(),
        |fields| {
            fields
                .iter()
                .filter_map(|(name, value)| {
                    let part = match value {
                        Value::Object(_) => value.get("id").and_then(leaf),
                        Value::Array(rows) if rows.iter().any(Value::is_object) => {
                            Some(format!("{} rows", rows.len()))
                        }
                        _ => leaf(value),
                    }?;
                    Some(format!("{} {part}", terminal_text(name)))
                })
                .collect::<Vec<_>>()
                .join(", ")
        },
    )
}

fn write_field(out: &mut String, name: &str, value: &Value) {
    if let Some(display) = leaf(value).or_else(|| {
        value
            .is_object()
            .then(|| row_text(value))
            .filter(|s| !s.is_empty())
    }) {
        writeln!(out, "{} {display}", terminal_text(name)).unwrap();
    } else if let Some(rows) = value.as_array().filter(|rows| !rows.is_empty()) {
        writeln!(out, "{} ({} rows)", terminal_text(name), rows.len()).unwrap();
        for row in rows {
            let display = row_text(row);
            if !display.is_empty() {
                writeln!(out, "  {display}").unwrap();
            }
        }
    }
}
