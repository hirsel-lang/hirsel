pub use hirsel_host_tools::envelope::{
    Effect, ExitClass, NextAction, Outcome, Refusal, RefusalCode, RetryPolicy,
};
use serde_json::Value;
use std::borrow::Cow;
use std::fmt::Display;
use std::ops::{Deref, DerefMut};

pub struct Failure {
    pub refusal: Refusal,
    #[cfg(test)]
    exit_override: Option<i32>,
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
        Self {
            refusal,
            #[cfg(test)]
            exit_override: None,
        }
    }

    #[cfg(test)]
    pub fn with_exit(mut self, exit: i32) -> Self {
        self.exit_override = Some(exit);
        self
    }

    #[cfg(test)]
    pub fn field(&self) -> Option<&str> {
        self.refusal.field.as_deref()
    }

    #[cfg(test)]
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
        }
    }

    #[cfg(test)]
    pub fn fail(&mut self, failure: Failure) {
        let exit = failure.exit_code();
        let diagnostic = hirsel_host_tools::envelope::Diagnostic::from_refusal(&failure.refusal);
        self.inner
            .fail_with_exit(exit, failure.refusal, vec![diagnostic]);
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

    #[cfg(test)]
    pub fn result_mut(&mut self) -> &mut Value {
        self.inner
            .result
            .get_or_insert_with(|| serde_json::json!({}))
    }

    pub fn result_ref(&self) -> &Value {
        static NULL: Value = Value::Null;
        self.inner.result.as_ref().unwrap_or(&NULL)
    }

    pub fn set_outcome(&mut self, kind: impl Into<String>, effect: Effect) {
        self.inner.outcome = Outcome::new(kind, effect);
    }
}
