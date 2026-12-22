use super::PivDeviceDiscovery;
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey};
use std::time::SystemTime;
use tokio_util::sync::CancellationToken;

/// Discovery must not prompt for a PIN or modify a device.
pub trait PivSetupService: Send + Sync {
    fn creation_device(&self) -> impl Future<Output = Result<PivDeviceDiscovery, PivError>> + Send;
    fn recovery_candidates(
        &self,
    ) -> impl Future<Output = Result<Vec<(PivPublicKey, SystemTime)>, PivError>> + Send;
    fn create(
        &self,
        serial: u32,
        algorithm: PivKeyAlgorithm,
        cancellation: &CancellationToken,
    ) -> impl Future<Output = Result<PivPublicKey, PivError>> + Send;
}
