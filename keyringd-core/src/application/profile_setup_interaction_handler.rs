use super::{ApplicationError, DeviceKeySetupConfig, ProfileSetupProgress};

/// Interaction with the caller during one setup execution.
/// Pending responses may be dropped when the caller cancels setup.
pub trait ProfileSetupInteractionHandler: Send {
    fn report_progress(&mut self, progress: ProfileSetupProgress);

    /// Return the zero-based index in this ordered list of recovery labels.
    fn select_roaming_key(
        &mut self,
        labels: Vec<String>,
    ) -> impl Future<Output = Result<usize, ApplicationError>> + Send;

    /// Called after creation or recovery, before generating any local key material.
    fn configure_device_key(
        &mut self,
    ) -> impl Future<Output = Result<DeviceKeySetupConfig, ApplicationError>> + Send;
}
