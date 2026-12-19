//! Injectable clock abstraction for deterministic time control in tests and low-overhead
//! channel-backed waiting in production.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};

/// Time source and interruptible sleep abstraction.
///
/// Injecting `Clock` lets `Collector` run at real 1-second wall-clock intervals in
/// production while running hundreds of simulated minutes in milliseconds during tests.
pub trait Clock {
    /// Monotonic instant used for elapsed time and deadlines.
    fn monotonic(&self) -> Instant;

    /// Returns the current UTC timestamp.
    fn now_utc(&self) -> DateTime<Utc>;

    /// Waits up to `duration`, returning `true` immediately if a stop signal arrives on
    /// `stop_rx` (or if the channel disconnects), or `false` once `duration` has elapsed.
    fn wait_or_stop(&self, duration: Duration, stop_rx: &mpsc::Receiver<()>) -> bool;
}

/// Real wall-clock implementation backed by `Utc::now()` and `mpsc::Receiver::recv_timeout`.
///
/// # Efficiency & Concurrency Note
/// Instead of calling `std::thread::sleep(1s)` (which forces Ctrl+C shutdown to wait up to a
/// full second and tempts polling), `recv_timeout(duration)` puts the thread to sleep in the
/// OS kernel and wakes it *immediately* when the Ctrl+C handler sends on the channel.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl SystemClock {
    /// Creates a new [`SystemClock`].
    pub fn new() -> Self {
        Self
    }
}

impl Clock for SystemClock {
    fn monotonic(&self) -> Instant {
        Instant::now()
    }
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn wait_or_stop(&self, duration: Duration, stop_rx: &mpsc::Receiver<()>) -> bool {
        match stop_rx.recv_timeout(duration) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => false,
        }
    }
}

/// Deterministic clock for unit tests; `wait_or_stop` advances time instantaneously without sleeping.
#[derive(Debug, Clone)]
pub struct FakeClock {
    now: Arc<Mutex<(DateTime<Utc>, Instant)>>,
}

impl FakeClock {
    /// Creates a [`FakeClock`] initialized to `start_utc`.
    pub fn new(start_utc: DateTime<Utc>) -> Self {
        Self {
            now: Arc::new(Mutex::new((start_utc, Instant::now()))),
        }
    }

    /// Manually advances the simulated clock by `duration`.
    pub fn advance(&self, duration: Duration) {
        if let Ok(mut guard) = self.now.lock() {
            if let Ok(delta) = TimeDelta::from_std(duration) {
                guard.0 += delta;
                guard.1 += duration;
            }
        }
    }

    /// Sets the simulated clock to an exact UTC instant.
    pub fn set(&self, instant: DateTime<Utc>) {
        if let Ok(mut guard) = self.now.lock() {
            guard.0 = instant;
        }
    }
}

impl Clock for FakeClock {
    fn monotonic(&self) -> Instant {
        self.now
            .lock()
            .map(|g| g.1)
            .unwrap_or_else(|_| Instant::now())
    }
    fn now_utc(&self) -> DateTime<Utc> {
        self.now
            .lock()
            .map(|guard| guard.0)
            .unwrap_or_else(|_| Utc::now())
    }

    fn wait_or_stop(&self, duration: Duration, stop_rx: &mpsc::Receiver<()>) -> bool {
        match stop_rx.try_recv() {
            Ok(()) | Err(mpsc::TryRecvError::Disconnected) => true,
            Err(mpsc::TryRecvError::Empty) => {
                self.advance(duration);
                false
            }
        }
    }
}
