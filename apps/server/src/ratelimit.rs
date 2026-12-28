use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// In-memory login rate limiter.
///
/// Keyed by normalized email. After `max_attempts` failures inside `window`,
/// further attempts are rejected for `lockout`. Single-process scope —
/// adequate for the current deployment; a shared store can replace it later.
#[derive(Debug)]
pub struct LoginLimiter {
    inner: Mutex<HashMap<String, AttemptState>>,
    max_attempts: u32,
    window: Duration,
    lockout: Duration,
}

#[derive(Debug)]
struct AttemptState {
    failures: u32,
    window_start: Instant,
    locked_until: Option<Instant>,
}

impl LoginLimiter {
    pub fn new(max_attempts: u32, window: Duration, lockout: Duration) -> Self {
        LoginLimiter {
            inner: Mutex::new(HashMap::new()),
            max_attempts,
            window,
            lockout,
        }
    }

    /// Returns `true` if the key is currently locked out.
    pub fn is_locked(&self, key: &str) -> bool {
        let now = Instant::now();
        match self.inner.lock() {
            Ok(map) => match map.get(key) {
                Some(state) => state.locked_until.map(|until| until > now).unwrap_or(false),
                None => false,
            },
            Err(_) => false,
        }
    }

    /// Record a failed login attempt; locks the key when the threshold is hit.
    pub fn record_failure(&self, key: &str) {
        let now = Instant::now();
        if let Ok(mut map) = self.inner.lock() {
            let state = map.entry(key.to_owned()).or_insert(AttemptState {
                failures: 0,
                window_start: now,
                locked_until: None,
            });
            if now.duration_since(state.window_start) > self.window {
                state.failures = 0;
                state.window_start = now;
                state.locked_until = None;
            }
            state.failures += 1;
            if state.failures >= self.max_attempts {
                state.locked_until = Some(now + self.lockout);
            }
        }
    }

    /// Clear failure state after a successful login.
    pub fn record_success(&self, key: &str) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_after_max_failures() {
        let limiter = LoginLimiter::new(3, Duration::from_secs(60), Duration::from_secs(300));
        assert!(!limiter.is_locked("a@b.c"));
        limiter.record_failure("a@b.c");
        limiter.record_failure("a@b.c");
        assert!(!limiter.is_locked("a@b.c"));
        limiter.record_failure("a@b.c");
        assert!(limiter.is_locked("a@b.c"));
        limiter.record_success("a@b.c");
        assert!(!limiter.is_locked("a@b.c"));
    }
}
