/// Monotonically increasing identifier for async worker requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ReqId(u64);

impl ReqId {
    /// Returns the raw numeric identifier.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Issues monotonic `ReqId` values and drops stale async responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqSlot {
    latest: ReqId,
}

impl ReqSlot {
    /// Creates an empty slot with no issued requests.
    #[must_use]
    pub const fn new() -> Self {
        Self { latest: ReqId(0) }
    }

    /// Issues and stores the next `ReqId`.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> ReqId {
        self.latest = ReqId(self.latest.0.wrapping_add(1));
        self.latest
    }

    /// Returns the latest issued `ReqId`.
    #[must_use]
    pub const fn latest(self) -> ReqId {
        self.latest
    }

    /// Returns `true` only when `req` matches the latest issued identifier.
    #[must_use]
    pub const fn is_current(self, req: ReqId) -> bool {
        self.latest.0 != 0 && self.latest.0 == req.0
    }

    /// Applies `apply` only if `req` is current; drops stale results and returns `false`.
    pub fn accept<T>(&self, req: ReqId, value: T, apply: impl FnOnce(T)) -> bool {
        if self.is_current(req) {
            apply(value);
            true
        } else {
            false
        }
    }
}
