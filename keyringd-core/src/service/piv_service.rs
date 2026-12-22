use keyringd_piv::{PivError, PivPublicKey, PivSignature};
use std::future::Future;

pub trait PivService: Send + Sync {
    /// Sign the message without blocking the async runtime. The caller verifies the signature.
    fn sign(
        &self,
        key: &PivPublicKey,
        message: &[u8],
    ) -> impl Future<Output = Result<PivSignature, PivError>> + Send;
}
