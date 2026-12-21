use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Per-scan decision call budget. A limit of 0 disables the cap (matching the
/// Python backend's `jev_max_calls_per_scan <= 0` semantics).
#[derive(Debug)]
pub struct CallBudget {
    limit: usize,
    calls_made: AtomicUsize,
    logged: AtomicBool,
}

impl CallBudget {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            calls_made: AtomicUsize::new(0),
            logged: AtomicBool::new(false),
        }
    }

    pub fn try_acquire(&self) -> bool {
        if self.limit == 0 {
            return true;
        }
        let result = self
            .calls_made
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |current| {
                (current < self.limit).then_some(current + 1)
            });
        if result.is_ok() {
            return true;
        }
        if !self.logged.swap(true, Ordering::SeqCst) {
            log::info!(
                "Decision call budget ({} per scan) exhausted; remaining decisions fall back to deterministic scoring.",
                self.limit
            );
        }
        false
    }

    pub fn reset(&self) {
        self.calls_made.store(0, Ordering::SeqCst);
        self.logged.store(false, Ordering::SeqCst);
    }

    pub fn calls_made(&self) -> usize {
        self.calls_made.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_limit_and_resets() {
        let budget = CallBudget::new(2);
        assert!(budget.try_acquire());
        assert_eq!(budget.calls_made(), 1);
        assert!(budget.try_acquire());
        assert_eq!(budget.calls_made(), 2);
        assert!(!budget.try_acquire());
        assert!(!budget.try_acquire());
        assert_eq!(budget.calls_made(), 2);
        budget.reset();
        assert_eq!(budget.calls_made(), 0);
        assert!(budget.try_acquire());
    }

    #[test]
    fn zero_limit_disables_accounting() {
        let budget = CallBudget::new(0);
        for _ in 0..10 {
            assert!(budget.try_acquire());
        }
        assert_eq!(budget.calls_made(), 0);
    }
}
