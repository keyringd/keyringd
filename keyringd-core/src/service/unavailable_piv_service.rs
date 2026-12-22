use super::{PivDeviceDiscovery, PivService, PivSetupService};
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey, PivSignature};

/// Default for applications constructed without a PIV backend.
pub struct UnavailablePivService;

impl PivService for UnavailablePivService {
    async fn sign(&self, _key: &PivPublicKey, _message: &[u8]) -> Result<PivSignature, PivError> {
        Err(PivError::Unavailable)
    }
}

impl PivSetupService for UnavailablePivService {
    async fn creation_device(&self) -> Result<PivDeviceDiscovery, PivError> {
        Err(PivError::Unavailable)
    }

    async fn recovery_candidates(
        &self,
    ) -> Result<Vec<(PivPublicKey, std::time::SystemTime)>, PivError> {
        // Passkey recovery remains available without a PIV backend.
        Ok(Vec::new())
    }

    async fn create(
        &self,
        _: u32,
        _: PivKeyAlgorithm,
        _: &tokio_util::sync::CancellationToken,
    ) -> Result<PivPublicKey, PivError> {
        Err(PivError::Unavailable)
    }
}
