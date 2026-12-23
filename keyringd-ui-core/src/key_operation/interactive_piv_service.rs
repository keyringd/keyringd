use super::KeyOperationCoordinator;
use keyringd_core::{
    execution::ExecutionId,
    service::{PivService, PivSetupService},
};
use keyringd_piv::{
    PivDevice, PivDeviceAvailability, PivError, PivKeyAlgorithm, PivPublicKey, PivSignature,
};
use std::{sync::Arc, time::SystemTime};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct InteractivePivService {
    handler: Arc<KeyOperationCoordinator>,
}

impl InteractivePivService {
    pub fn new(handler: Arc<KeyOperationCoordinator>) -> Self {
        Self { handler }
    }

    // PC/SC calls block. Keep the action and execution available for PIN prompts.
    async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(Self) -> Result<T, PivError> + Send + 'static,
    ) -> Result<T, PivError> {
        let id = ExecutionId::current().expect("PIV operation requires an active execution");
        let service = self.clone();
        tokio::task::spawn_blocking(move || id.sync_scope(|| operation(service)))
            .await
            .map_err(|e| PivError::Backend(e.into()))?
    }
}

impl PivService for InteractivePivService {
    async fn sign(&self, key: &PivPublicKey, data: &[u8]) -> Result<PivSignature, PivError> {
        let key = key.clone();
        let data = data.to_vec();
        self.run(move |service| PivDevice::sign(&key, &data, service.handler.as_ref()))
            .await
    }
}

impl PivSetupService for InteractivePivService {
    async fn find_creation_device(&self) -> Result<PivDeviceAvailability, PivError> {
        self.run(|_| PivDevice::find_creation_device()).await
    }
    async fn list_keys(&self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        self.run(|_| PivDevice::list_keys()).await
    }
    async fn create_key(
        &self,
        serial: u32,
        algorithm: PivKeyAlgorithm,
        cancellation: &CancellationToken,
    ) -> Result<PivPublicKey, PivError> {
        let cancellation = cancellation.clone();
        self.run(move |service| {
            let check = || {
                if cancellation.is_cancelled() {
                    Err(PivError::Cancelled)
                } else {
                    Ok(())
                }
            };
            PivDevice::use_for_creation(serial, |session| {
                check()?;
                session.create_key(algorithm, service.handler.as_ref(), check)
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_operation::KeyOperationEvent;
    use crate::pin_prompt_window::SecurityKeyPinPrompt;
    use keyringd_core::application::RoamingKeyChoice;
    use keyringd_piv::PivInteractionHandler;

    keyringd_testkit::scenario! {
        group "InteractivePivService" {
            case "A blocking PIV worker prompts through the initiating action" {
                async: tokio;
                timeout: std::time::Duration::from_secs(10);
                verify "distinguish setup cancellation from a dropped PIN response" {
                    for cancelled in [true, false] {
                        let (handler, _standalone) = KeyOperationCoordinator::channel();
                        let mut action = handler.begin_profile_setup(RoamingKeyChoice::Existing);
                        let id = action.id();
                        let cancel = action.cancellation_token();
                        let mut events = action.take_events();
                        let service = InteractivePivService::new(handler);
                        let interaction = keyringd_piv::InteractionId::new(keyringd_piv::OperationId::new(7), 1);
                        let request = keyringd_piv::PinInteraction::new(interaction, false);
                        let worker = tokio::spawn(action.run(async move {
                            ExecutionId::generate().scope(service.run(move |service| service.handler.request_pin(request))).await
                        }));
                        let Some((recipient, KeyOperationEvent::PinRequested { request_id, prompt, response })) =
                            events.receive().await else { panic!("expected a PIV PIN prompt") };
                        assert_eq!(recipient, id);
                        assert_eq!(request_id, interaction.into());
                        assert!(matches!(prompt, SecurityKeyPinPrompt::Piv { .. }));
                        if cancelled {
                            cancel.cancel();
                            assert!(matches!(worker.await.unwrap(), Err(PivError::Cancelled)));
                            drop(response);
                        } else {
                            drop(response);
                            assert!(matches!(worker.await.unwrap(), Err(PivError::Backend(_))));
                        }
                    }
                }
            }
        }
    }
}
