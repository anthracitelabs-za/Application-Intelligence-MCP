//! Cooperative operation deadline (AUD-041).
//!
//! An earlier implementation checked the elapsed time *after* a synchronous body
//! returned and reported the result as a timeout. That is detection, not
//! enforcement: the work had already run to completion and committed. The review
//! was right to reject it, and this module replaces it.
//!
//! The mechanism is a checkpoint. Long-running work calls [`Deadline::check`] at
//! points where stopping is safe — before a transaction begins, before it commits,
//! between batches. A check that has passed its budget returns
//! [`Error`](crate::error::Error) with `LimitExceeded`, which unwinds through the
//! normal error path. Because every write is inside one SQLite transaction that is
//! dropped rather than committed on error, an aborted operation leaves the store as
//! it was, and the caller is told that nothing was written.
//!
//! What this does not do, stated plainly: it cannot interrupt a single long SQL
//! statement, and it cannot stop a call that never reaches a checkpoint. Those
//! remain outstanding and are listed as such in `docs/resource-limits.md`. Stating
//! the boundary is the point — the previous version claimed a wall-clock limit it
//! did not have.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::{Error, ErrorCode};

/// Shared state for one operation, so an abort can be observed after it unwinds.
#[derive(Clone, Default)]
pub struct OperationState {
    /// Milliseconds from start to the moment a checkpoint aborted, if it did.
    aborted_after_ms: Arc<AtomicU64>,
    /// Path the checkpoint took, for accurate reporting.
    abort_reason: Arc<Mutex<Option<String>>>,
}

impl OperationState {
    fn record_abort(&self, reason: String, elapsed: Duration) {
        self.aborted_after_ms
            .store(elapsed.as_millis() as u64, Ordering::SeqCst);
        if let Ok(mut slot) = self.abort_reason.lock() {
            *slot = Some(reason);
        }
    }

    /// Whether the operation was aborted at a checkpoint, and why.
    pub fn aborted(&self) -> Option<(String, u64)> {
        let reason = self.abort_reason.lock().ok()?.clone()?;
        Some((reason, self.aborted_after_ms.load(Ordering::SeqCst)))
    }

    /// The stage name alone, for the error's structured detail.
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

    /// The checkpoint. Call before starting a write and again before committing it.
    ///
    /// `stage` names where the check happened so the error says whether anything
    /// could have been written: a check before a transaction begins means nothing
    /// was attempted, a check before commit means the transaction will be dropped.
    pub fn check(&mut self, stage: &str) -> Result<(), Error> {
        self.checkpoints += 1;
        if self.elapsed() <= self.budget {
            return Ok(());
        }
        let elapsed = self.elapsed();
        let reason = format!("deadline passed at {stage}");
        self.state.record_abort(reason.clone(), elapsed);
        let pre_commit = !stage.starts_with("after-");
        Err(Error::new(
            ErrorCode::LimitExceeded,
            if pre_commit {
                format!(
                    "operation exceeded max_operation_seconds ({}s) at {stage} after {}ms; \
                     the transaction was dropped rather than committed, so nothing from \
                     this call was written",
                    self.budget.as_secs(),
                    elapsed.as_millis()
                )
            } else {
                format!(
                    "operation exceeded max_operation_seconds ({}s) at {stage} after {}ms; \
                     work prior to this checkpoint may have already completed",
                    self.budget.as_secs(),
                    elapsed.as_millis()
                )
            },
        )
        .with_detail(serde_json::json!({
            "limit_name": "max_operation_seconds",
            "limit_value": self.budget.as_secs(),
            "observed_ms": elapsed.as_millis() as u64,
            "aborted_at": stage,
            "rolled_back": pre_commit,
            "committed_nothing": pre_commit,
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
            let (done, _) = cvar
                .wait_timeout(done, remaining)
                .unwrap_or_else(|e| e.into_inner());
            if !*done {
                state.record_abort(
                    "deadline passed inside sqlite statement".into(),
                    started.elapsed(),
                );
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
        let error = deadline.check("before-commit").expect_err("must abort");
        assert_eq!(error.code, ErrorCode::LimitExceeded);
        assert!(error.message.contains("dropped rather than committed"));
        let detail = error.detail.expect("structured detail");
        assert_eq!(detail["rolled_back"], true);
        assert_eq!(detail["committed_nothing"], true);
        assert_eq!(detail["aborted_at"], "before-commit");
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
