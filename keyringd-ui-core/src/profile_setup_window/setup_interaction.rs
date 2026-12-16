use super::{ProfileSetupSession, ProfileSetupWindowEvent};
use crate::runtime::UiEventSender;
use keyringd_core::application::{
    ApplicationError, DeviceKeySetupConfig, PasskeyCredentialCandidate, ProfileSetupInteraction,
    ProfileSetupProgress,
};
use keyringd_core::model::roaming_key::CredentialId;

pub(super) struct SetupInteraction<'a> {
    pub session: &'a ProfileSetupSession,
    pub events: UiEventSender<ProfileSetupWindowEvent>,
    pub config: DeviceKeySetupConfig,
}

impl ProfileSetupInteraction for SetupInteraction<'_> {
    fn report_progress(&mut self, progress: ProfileSetupProgress) {
        self.events.send(self.session.progressed(progress));
    }

    async fn select_credential(
        &mut self,
        candidates: Vec<PasskeyCredentialCandidate>,
    ) -> Result<CredentialId, ApplicationError> {
        self.session
            .select_credential(candidates, |candidates| {
                self.events
                    .send(ProfileSetupWindowEvent::CredentialSelectionRequested(
                        candidates,
                    ));
            })
            .await
    }

    async fn configure_device_key(&mut self) -> Result<DeviceKeySetupConfig, ApplicationError> {
        Ok(self.config.clone())
    }
}
