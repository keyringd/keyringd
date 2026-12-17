use super::{
    ApplicationError, DeviceKeySetupConfig, PasskeyCredentialCandidate, ProfileSetupProgress,
};
use crate::model::roaming_key::CredentialId;

/// Interaction with the caller during one setup execution.
/// Pending responses may be dropped when the caller cancels setup.
pub trait ProfileSetupInteraction: Send {
    fn report_progress(&mut self, progress: ProfileSetupProgress);

    fn select_credential(
        &mut self,
        candidates: Vec<PasskeyCredentialCandidate>,
    ) -> impl Future<Output = Result<CredentialId, ApplicationError>> + Send;

    /// Only an explicit selection of a creation candidate authorizes a retired slot write.
    fn select_piv(
        &mut self,
        _candidates: Vec<super::PivCandidate>,
    ) -> impl Future<Output = Result<usize, ApplicationError>> + Send {
        std::future::ready(Err(ApplicationError::OperationCanceled))
    }

    /// Called after creation or recovery, before generating any local key material.
    fn configure_device_key(
        &mut self,
    ) -> impl Future<Output = Result<DeviceKeySetupConfig, ApplicationError>> + Send;
}
