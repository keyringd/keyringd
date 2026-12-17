use crate::service::{PivDeviceDiscovery, PivService, PivSetupService};
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey, PivSignature};
pub struct TestPivService;
impl PivService for TestPivService {
    async fn sign(&self, _: &PivPublicKey, _: &[u8]) -> Result<PivSignature, PivError> {
        panic!("unexpected PIV signature")
    }
}
impl PivSetupService for TestPivService {
    async fn creation_device(&self) -> Result<PivDeviceDiscovery, PivError> {
        panic!("unexpected PIV discovery")
    }
    async fn create(
        &self,
        _: u32,
        _: PivKeyAlgorithm,
        _: &tokio_util::sync::CancellationToken,
    ) -> Result<PivPublicKey, PivError> {
        panic!("unexpected PIV creation")
    }
    async fn recovery_candidates(
        &self,
    ) -> Result<Vec<(PivPublicKey, std::time::SystemTime)>, PivError> {
        Ok(Vec::new())
    }
}
