use std::ffi::OsString;

#[cfg(test)]
#[path = "dev_diag_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DevDiag {
    TraceRequestPhases,
}

impl DevDiag {
    pub fn key(self) -> Option<&'static str> {
        #[cfg(any(debug_assertions, feature = "dev-diagnostics"))]
        {
            Some(match self {
                Self::TraceRequestPhases => "HIRSEL_TRACE_REQUEST_PHASES",
            })
        }
        #[cfg(not(any(debug_assertions, feature = "dev-diagnostics")))]
        {
            None
        }
    }

    pub fn get(self) -> Option<OsString> {
        self.key().and_then(std::env::var_os)
    }
}
