use crate::service::PivKeyCreationResult;
use crate::service::PivService;
use keyringd_piv::{PivError, PivKeyAlgorithm, PivPublicKey, PivSignature};
pub struct TestPivService;
impl PivService for TestPivService {
    async fn try_create_key(&self, _: PivKeyAlgorithm) -> Result<PivKeyCreationResult, PivError> {
        panic!("unexpected PIV creation")
    }
    async fn list_keys(&self) -> Result<Vec<(PivPublicKey, std::time::SystemTime)>, PivError> {
        Ok(Vec::new())
    }

    async fn sign(&self, _: &PivPublicKey, _: &[u8]) -> Result<PivSignature, PivError> {
        panic!("unexpected PIV signature")
    }
}
