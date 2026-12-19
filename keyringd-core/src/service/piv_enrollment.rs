use crate::application::{ApplicationError, PivCandidate};
use crate::model::roaming_key::PivKey;
use tokio_util::sync::CancellationToken;

/// Blocking device operations. Discovery must not prompt for PINs or write to a token.
pub trait PivEnrollment: Send + Sync {
    fn creation_devices(&self) -> Result<Vec<u32>, ApplicationError>;
    fn recovery_candidates(&self) -> Result<Vec<PivCandidate>, ApplicationError>;
    fn create(
        &self,
        serial: u32,
        p384: bool,
        cancellation: &CancellationToken,
    ) -> Result<PivKey, ApplicationError>;
}
