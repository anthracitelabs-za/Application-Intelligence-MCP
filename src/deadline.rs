//! Cooperative operation deadline (AUD-041).
//!
//! Checkpoints can stop work that has not started. An interrupt request is not
//! evidence of a rollback or even that a statement was running. The operation
//! boundary must report the actual result and distinguish unknown durable effects.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::{Error, ErrorCode};

/// Diagnostic events, not proof of transactional outcome.
#[derive(Clone, Default)]
pub struct OperationState {
    event: Arc<Mutex<Option<(String, u64)>>>,
    interrupt_requested: Arc<AtomicBool>,
}

impl OperationState {
    fn record_checkpoint(&self, reason: String, elapsed: Duration) {
        if let Ok(mut slot) = self.event.lock() {
            *slot = Some((reason, elapsed.as_millis() as u64));
        }
    }

    fn record_interrupt_request(&self, elapsed: Duration) {
        self.interrupt_requested.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.event.lock()
            && slot.is_none()
        {
            *slot = Some((
                "sqlite interrupt requested".into(),
                elapsed.as_millis() as u64,
            ));
        }
    }

    /// A deadline event was observed; this does not establish cancellation.
    pub fn aborted(&self) -> Option<(String, u64)> {
        self.event.lock().ok()?.clone()
    }

    pub fn interrupt_requested(&self) -> bool {
        self.interrupt_requested.load(Ordering::SeqCst)
    }

    pub fn aborted_stage(&self) -> Option<String> {
        self.aborted().map(|(reason, _)| {
            reason
                .strip_prefix("deadline passed at ")
                .unwrap_or(&reason)
                .to_string()
        })
    }
}

/// A deadline for one tool call.
#[derive(Clone)]
pub struct Deadline {
    started: Instant,
    budget: Duration,
    state: OperationState,
    checkpoints: u64,
}

impl Deadline {
    pub fn new(budget: Duration) -> Self {
        Self {
            started: Instant::now(),
            budget,
            state: OperationState::default(),
            checkpoints: 0,
        }
    }

    /// The point at which the operation must have stopped.
    pub fn expires_at(&self) -> Instant {
        self.started + self.budget
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn remaining(&self) -> Duration {
        self.budget.saturating_sub(self.elapsed())
    }

    pub fn state(&self) -> &OperationState {
        &self.state
    }

    /// How many times a checkpoint was tested. Exposed so a test can prove the
    /// deadline is actually consulted rather than merely constructed.
    pub fn checkpoints(&self) -> u64 {
        self.checkpoints
    }

    /// A generic checkpoint cannot infer whether earlier effects committed.
    pub fn check(&mut self, stage: &str) -> Result<(), Error> {
        self.checkpoint(stage, false)
    }

    /// Use only before any requested work has begun.
    pub fn check_before_work(&mut self, stage: &str) -> Result<(), Error> {
        self.checkpoint(stage, true)
    }

    fn checkpoint(&mut self, stage: &str, before_work: bool) -> Result<(), Error> {
        self.checkpoints += 1;
        if self.elapsed() < self.budget {
            return Ok(());
        }
        let elapsed = self.elapsed();
        self.state
            .record_checkpoint(format!("deadline passed at {stage}"), elapsed);
        let explanation = if before_work {
            "requested work did not start"
        } else {
            "earlier effects may have committed; inspect durable state before retrying"
        };
        Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("operation exceeded max_operation_seconds ({}s) at {stage} after {}ms; {explanation}", self.budget.as_secs(), elapsed.as_millis()),
        ).with_detail(serde_json::json!({
            "limit_name": "max_operation_seconds",
            "limit_value": self.budget.as_secs(),
            "observed_ms": elapsed.as_millis() as u64,
            "aborted_at": stage,
            "operation_outcome": "stopped_at_checkpoint",
            "commit_outcome": if before_work { "not_started" } else { "unknown" },
            "cancelled": before_work.then_some(true),
            "rolled_back": before_work.then_some(false),
            "committed_nothing": before_work.then_some(true),
        })))
    }

    /// Consumes the deadline and reports what happened, for the call's response.
    pub fn outcome(&self) -> serde_json::Value {
        serde_json::json!({
            "checkpoints": self.checkpoints,
            "elapsed_ms": self.elapsed().as_millis() as u64,
            "budget_seconds": self.budget.as_secs(),
        })
    }

    /// REV-011: arms a SQLite interrupt guard on `conn` that calls
    /// `InterruptHandle::interrupt()` if this deadline expires while a SQLite
    /// statement is executing. Dropping the guard disarms it immediately.
    pub fn arm_sqlite_interrupt(&self, conn: &rusqlite::Connection) -> SqliteInterruptGuard {
        let handle = conn.get_interrupt_handle();
        let remaining = self.remaining();
        let started = self.started;
        let state = self.state.clone();
        let signal = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let signal_bg = Arc::clone(&signal);
        let thread = std::thread::spawn(move || {
            let (lock, cvar) = &*signal_bg;
            let done = lock.lock().unwrap_or_else(|e| e.into_inner());
            if *done {
                return;
            }
            let (done, timeout) = cvar
                .wait_timeout_while(done, remaining, |done| !*done)
                .unwrap_or_else(|e| e.into_inner());
            if !*done && timeout.timed_out() {
                state.record_interrupt_request(started.elapsed());
                handle.interrupt();
            }
        });
        SqliteInterruptGuard {
            signal,
            thread: Some(thread),
        }
    }
}

/// RAII guard returned by [`Deadline::arm_sqlite_interrupt`].
///
/// Dropping the guard signals the watchdog thread to exit immediately without
/// interrupting SQLite.
pub struct SqliteInterruptGuard {
    signal: Arc<(Mutex<bool>, std::sync::Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for SqliteInterruptGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.signal;
        if let Ok(mut done) = lock.lock() {
            *done = true;
            cvar.notify_all();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkpoint_within_budget_passes() {
        let mut deadline = Deadline::new(Duration::from_secs(60));
        assert!(deadline.check("before-write").is_ok());
        assert_eq!(deadline.checkpoints(), 1);
        assert!(deadline.state().aborted().is_none());
    }

    #[test]
    fn a_checkpoint_past_budget_aborts_and_says_nothing_was_written() {
        let mut deadline = Deadline::new(Duration::from_millis(0));
        std::thread::sleep(Duration::from_millis(2));
        let error = deadline
            .check_before_work("before-work")
            .expect_err("must abort");
        assert_eq!(error.code, ErrorCode::LimitExceeded);
        assert!(error.message.contains("requested work did not start"));
        let detail = error.detail.expect("structured detail");
        assert_eq!(detail["rolled_back"], false);
        assert_eq!(detail["commit_outcome"], "not_started");
        assert_eq!(detail["committed_nothing"], true);
        assert_eq!(detail["aborted_at"], "before-work");
    }

    #[test]
    fn the_state_records_where_the_abort_happened() {
        let mut deadline = Deadline::new(Duration::from_millis(0));
        std::thread::sleep(Duration::from_millis(2));
        let _ = deadline.check("between-batches");
        let (reason, _ms) = deadline.state().aborted().expect("abort recorded");
        assert!(reason.contains("between-batches"));
    }

    #[test]
    fn sqlite_interrupt_guard_interrupts_long_running_query() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let deadline = Deadline::new(Duration::from_millis(10));
        let _guard = deadline.arm_sqlite_interrupt(&conn);
        let result: rusqlite::Result<i64> = conn.query_row(
            "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 50000000) SELECT COUNT(*) FROM cnt",
            [],
            |row| row.get(0),
        );
        drop(_guard);
        assert!(
            result.is_err(),
            "long-running SQLite query must be interrupted when deadline expires"
        );
        let (reason, _) = deadline.state().aborted().expect("abort recorded");
        assert!(reason.contains("sqlite"));
    }
}
