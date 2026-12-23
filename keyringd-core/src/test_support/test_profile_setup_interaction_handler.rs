use crate::application::{
    ApplicationError, DeviceKeySetupConfig, ProfileSetupInteractionHandler, ProfileSetupProgress,
};

struct TestProfileSetupInteractionHandler<P, S, C> {
    progress: P,
    select: S,
    configure: C,
}

impl<P, S, C, F, G> ProfileSetupInteractionHandler for TestProfileSetupInteractionHandler<P, S, C>
where
    P: FnMut(ProfileSetupProgress) + Send,
    S: FnMut(Vec<String>) -> F + Send,
    F: Future<Output = Result<usize, ApplicationError>> + Send,
    C: FnMut() -> G + Send,
    G: Future<Output = Result<DeviceKeySetupConfig, ApplicationError>> + Send,
{
    fn report_progress(&mut self, progress: ProfileSetupProgress) {
        (self.progress)(progress)
    }
    async fn select_roaming_key(
        &mut self,
        candidates: Vec<String>,
    ) -> Result<usize, ApplicationError> {
        (self.select)(candidates).await
    }
    async fn configure_device_key(&mut self) -> Result<DeviceKeySetupConfig, ApplicationError> {
        (self.configure)().await
    }
}

pub fn setup_interaction<F, G>(
    progress: impl FnMut(ProfileSetupProgress) + Send,
    select: impl FnMut(Vec<String>) -> F + Send,
    configure: impl FnMut() -> G + Send,
) -> impl ProfileSetupInteractionHandler
where
    F: Future<Output = Result<usize, ApplicationError>> + Send,
    G: Future<Output = Result<DeviceKeySetupConfig, ApplicationError>> + Send,
{
    TestProfileSetupInteractionHandler {
        progress,
        select,
        configure,
    }
}

pub fn default_setup_interaction() -> impl ProfileSetupInteractionHandler {
    setup_interaction(
        |_| {},
        reject_roaming_key_selection,
        || async { Ok(Default::default()) },
    )
}

pub fn setup_with_device_algorithm(
    signature_algorithm: keyringd_ssh_agent_protocol::SshSignatureAlgorithm,
) -> impl ProfileSetupInteractionHandler {
    setup_interaction(
        |_| {},
        reject_roaming_key_selection,
        move || {
            std::future::ready(Ok(DeviceKeySetupConfig {
                signature_algorithm: signature_algorithm.clone(),
                ..Default::default()
            }))
        },
    )
}

/// Test callback for scenarios where no credential selection is expected.
pub async fn reject_roaming_key_selection(_: Vec<String>) -> Result<usize, ApplicationError> {
    Err(crate::application::OperationRejectionReason::RoamingKeySelectionRequired.into())
}
