//! Progress and cooperative cancellation for long operations.
//!
//! An operation calls [`Control::step`] at safe points: between trials,
//! builds or batches, never in the middle of a write. Once the caller has
//! asked to cancel, the next step fails with [`ErrorCode::Cancelled`], and
//! the project and every output stay as they were, because VRE writes
//! projects and files only atomically, after the work is done.
use crate::{Error, ErrorCode, Result};
use schemars::JsonSchema;
use serde::Serialize;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Where an operation is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Progress {
    /// What it is doing now, such as `trial 2 of 4`.
    pub stage: String,
    /// Units of work finished.
    pub done: u64,
    /// Units of work in all, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

type Sink = Arc<dyn Fn(&Progress) + Send + Sync>;

/// Shared between the caller, which may cancel, and the operation, which
/// reports. Clones share the same flag and sink.
#[derive(Clone, Default)]
pub struct Control {
    cancelled: Arc<AtomicBool>,
    sink: Option<Sink>,
}

impl fmt::Debug for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Control")
            .field("cancelled", &self.is_cancelled())
            .field("reports", &self.sink.is_some())
            .finish()
    }
}

impl Control {
    /// A control that reports nowhere and is never cancelled until asked.
    pub fn new() -> Self {
        Self::default()
    }

    /// A control whose steps are passed to `sink`.
    pub fn with_progress(sink: impl Fn(&Progress) + Send + Sync + 'static) -> Self {
        Self {
            cancelled: Arc::default(),
            sink: Some(Arc::new(sink)),
        }
    }

    /// Ask the operation to stop at its next step.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Fail with `cancelled` once cancellation was asked.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            return Err(Error::cancelled());
        }
        Ok(())
    }

    /// Report a step, then fail with `cancelled` if cancellation was asked.
    pub fn step(&self, stage: impl Into<String>, done: u64, total: Option<u64>) -> Result<()> {
        self.check()?;
        if let Some(sink) = &self.sink {
            sink(&Progress {
                stage: stage.into(),
                done,
                total,
            });
        }
        self.check()
    }
}

impl Error {
    /// The caller cancelled the operation before it finished.
    pub fn cancelled() -> Self {
        Self::new(
            ErrorCode::Cancelled,
            "the operation was cancelled before it finished; the project and outputs are unchanged",
        )
        .with_hint("run it again to get the result")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn steps_report_until_the_caller_cancels() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let control = Control::with_progress(move |p| log.lock().unwrap().push(p.done));
        let caller = control.clone();
        control.step("first", 1, Some(3)).unwrap();
        caller.cancel();
        let error = control.step("second", 2, Some(3)).unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(*seen.lock().unwrap(), vec![1]);
        assert!(Control::new().step("free", 0, None).is_ok());
    }
}
