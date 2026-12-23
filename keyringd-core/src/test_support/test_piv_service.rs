use crate::service::{PivService, PivSetupService};
use keyringd_piv::PivDeviceAvailability;
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey, PivSignature};
pub struct TestPivService;
impl PivService for TestPivService {
    async fn sign(&self, _: &PivPublicKey, _: &[u8]) -> Result<PivSignature, PivError> {
        panic!("unexpected PIV signature")
    }
}
impl PivSetupService for TestPivService {
    async fn find_creation_device(&self) -> Result<PivDeviceAvailability, PivError> {
        panic!("unexpected PIV discovery")
    }
    async fn create_key(
        &self,
        _: u32,
        _: PivKeyAlgorithm,
        _: &tokio_util::sync::CancellationToken,
    ) -> Result<PivPublicKey, PivError> {
        panic!("unexpected PIV creation")
    }
    async fn list_keys(&self) -> Result<Vec<(PivPublicKey, std::time::SystemTime)>, PivError> {
        Ok(Vec::new())
    }
}
