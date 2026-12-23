use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies one PIV key creation or signing operation in this process.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct OperationId(u64);

impl OperationId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub(crate) fn generate() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self::new(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    pub fn span(self) -> tracing::Span {
        tracing::info_span!(target: "keyringd_context", "piv", op_id = self.0)
    }
}
