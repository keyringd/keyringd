use super::PivKeyCreationResult;
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey, PivSignature};
use std::future::Future;
use std::time::SystemTime;

pub trait PivService: Send + Sync {
    /// Scan once and create a key if exactly one compatible device is connected.
    /// Return Waiting only before prompting or making any changes.
    fn try_create_key(
        &self,
        algorithm: PivKeyAlgorithm,
    ) -> impl Future<Output = Result<PivKeyCreationResult, PivError>> + Send;

    /// List recoverable keys without prompting for a PIN or changing the device.
    fn list_keys(
        &self,
    ) -> impl Future<Output = Result<Vec<(PivPublicKey, SystemTime)>, PivError>> + Send;

    /// Sign the message without blocking the async runtime. The caller verifies the signature.
    fn sign(
        &self,
        key: &PivPublicKey,
        message: &[u8],
    ) -> impl Future<Output = Result<PivSignature, PivError>> + Send;
}
