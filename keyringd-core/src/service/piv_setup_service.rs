use keyringd_piv::PivDeviceAvailability;
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey};
use std::time::SystemTime;
use tokio_util::sync::CancellationToken;

/// Discovery must not prompt for a PIN or modify a device.
pub trait PivSetupService: Send + Sync {
    fn find_creation_device(
        &self,
    ) -> impl Future<Output = Result<PivDeviceAvailability, PivError>> + Send;
    fn list_keys(
        &self,
    ) -> impl Future<Output = Result<Vec<(PivPublicKey, SystemTime)>, PivError>> + Send;
    fn create_key(
        &self,
        serial: u32,
        algorithm: PivKeyAlgorithm,
        cancellation: &CancellationToken,
    ) -> impl Future<Output = Result<PivPublicKey, PivError>> + Send;
}
