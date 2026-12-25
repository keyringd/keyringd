use super::PivDeviceAvailability;
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey, PivSignature};
use std::future::Future;
use std::time::SystemTime;
use tokio_util::sync::CancellationToken;

pub trait PivService: Send + Sync {
    /// Find an enrollment device without prompting for a PIN or changing the device.
    fn find_creation_device(
        &self,
    ) -> impl Future<Output = Result<PivDeviceAvailability, PivError>> + Send;

    /// List recoverable keys without prompting for a PIN or changing the device.
    fn list_keys(
        &self,
    ) -> impl Future<Output = Result<Vec<(PivPublicKey, SystemTime)>, PivError>> + Send;

    fn create_key(
        &self,
        serial: u32,
        algorithm: PivKeyAlgorithm,
        cancellation: &CancellationToken,
    ) -> impl Future<Output = Result<PivPublicKey, PivError>> + Send;

    /// Sign the message without blocking the async runtime. The caller verifies the signature.
    fn sign(
        &self,
        key: &PivPublicKey,
        message: &[u8],
    ) -> impl Future<Output = Result<PivSignature, PivError>> + Send;
}
