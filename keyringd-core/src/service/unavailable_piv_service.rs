use super::PivService;
use keyringd_piv::{PivError, PivPublicKey, PivSignature};

/// Default for applications constructed without a PIV backend.
pub struct UnavailablePivService;

impl PivService for UnavailablePivService {
    async fn sign(&self, _key: &PivPublicKey, _message: &[u8]) -> Result<PivSignature, PivError> {
        Err(PivError::Unavailable)
    }
}
