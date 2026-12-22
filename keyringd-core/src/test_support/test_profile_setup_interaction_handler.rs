use crate::application::{
    ApplicationError, DeviceKeySetupConfig, PasskeyCredentialCandidate,
    ProfileSetupInteractionHandler, ProfileSetupProgress,
};
use crate::model::roaming_key::CredentialId;

struct TestProfileSetupInteractionHandler<P, S, C> {
    progress: P,
    select: S,
    configure: C,
}

impl<P, S, C, F, G> ProfileSetupInteractionHandler for TestProfileSetupInteractionHandler<P, S, C>
where
    P: FnMut(ProfileSetupProgress) + Send,
    S: FnMut(Vec<PasskeyCredentialCandidate>) -> F + Send,
    F: Future<Output = Result<CredentialId, ApplicationError>> + Send,
    C: FnMut() -> G + Send,
    G: Future<Output = Result<DeviceKeySetupConfig, ApplicationError>> + Send,
{
    fn report_progress(&mut self, progress: ProfileSetupProgress) {
        (self.progress)(progress)
    }
    async fn select_credential(
        &mut self,
        candidates: Vec<PasskeyCredentialCandidate>,
    ) -> Result<CredentialId, ApplicationError> {
        (self.select)(candidates).await
    }
    async fn configure_device_key(&mut self) -> Result<DeviceKeySetupConfig, ApplicationError> {
        (self.configure)().await
    }
}

pub fn setup_interaction<F, G>(
    progress: impl FnMut(ProfileSetupProgress) + Send,
    select: impl FnMut(Vec<PasskeyCredentialCandidate>) -> F + Send,
    configure: impl FnMut() -> G + Send,
) -> impl ProfileSetupInteractionHandler
where
    F: Future<Output = Result<CredentialId, ApplicationError>> + Send,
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
        super::reject_credential_selection,
        || async { Ok(Default::default()) },
    )
}

pub fn setup_with_device_algorithm(
    signature_algorithm: keyringd_ssh_agent_protocol::SshSignatureAlgorithm,
) -> impl ProfileSetupInteractionHandler {
    setup_interaction(
        |_| {},
        super::reject_credential_selection,
        move || {
            std::future::ready(Ok(DeviceKeySetupConfig {
                signature_algorithm: signature_algorithm.clone(),
                ..Default::default()
            }))
        },
    )
}
