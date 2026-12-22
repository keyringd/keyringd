use super::{
    ApplicationError, DeviceKeySetupConfig, PasskeyCredentialCandidate, ProfileSetupProgress,
};
use crate::model::roaming_key::CredentialId;

/// Interaction with the caller during one setup execution.
/// Pending responses may be dropped when the caller cancels setup.
pub trait ProfileSetupInteractionHandler: Send {
    fn report_progress(&mut self, progress: ProfileSetupProgress);

    fn select_credential(
        &mut self,
        candidates: Vec<PasskeyCredentialCandidate>,
    ) -> impl Future<Output = Result<CredentialId, ApplicationError>> + Send;

    /// Return the index of the selected PIV key in the supplied labels.
    fn select_piv_key(
        &mut self,
        _labels: Vec<String>,
    ) -> impl Future<Output = Result<usize, ApplicationError>> + Send {
        std::future::ready(Err(ApplicationError::OperationCanceled))
    }

    /// Called after creation or recovery, before generating any local key material.
    fn configure_device_key(
        &mut self,
    ) -> impl Future<Output = Result<DeviceKeySetupConfig, ApplicationError>> + Send;
}
