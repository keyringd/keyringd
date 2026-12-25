use super::KeyOperationCoordinator;
use keyringd_core::{
    application::{ActionId, PivWaitReason},
    execution::ExecutionId,
    service::{PivDeviceAvailability, PivService},
};
use keyringd_piv::{
    PivClient, PivDevice, PivDeviceSession, PivError, PivKeyAlgorithm, PivPublicKey, PivSignature,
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

    fn available_devices() -> Result<Vec<PivDevice>, PivError> {
        let devices = PivClient::scan_devices()?.devices;
        if devices.is_empty() {
            return Err(PivError::Unavailable);
        }
        Ok(devices)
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
    async fn find_creation_device(&self) -> Result<PivDeviceAvailability, PivError> {
        self.run(|_| {
            let scan = PivClient::scan_devices()?;
            let reason = match (scan.device_count(), scan.devices.as_slice()) {
                (0, _) => PivWaitReason::NotConnected,
                (1, [device]) => {
                    return Ok(PivDeviceAvailability::Ready {
                        serial: device.serial(),
                    });
                }
                (1, _) if scan.disabled == 1 => PivWaitReason::Disabled,
                (1, _) if scan.unsupported == 1 => PivWaitReason::Unsupported,
                (1, _) => PivWaitReason::Unavailable,
                _ => PivWaitReason::Multiple,
            };
            Ok(PivDeviceAvailability::Waiting(reason))
        })
        .await
    }
    async fn list_keys(&self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        self.run(|_| {
            let mut keys = Vec::new();
            for device in Self::available_devices()? {
                keys.extend(device.use_session(PivDeviceSession::list_keys)?);
            }
            Ok(keys)
        })
        .await
    }
    async fn create_key(
        &self,
        serial: u32,
        algorithm: PivKeyAlgorithm,
        cancellation: &CancellationToken,
    ) -> Result<PivPublicKey, PivError> {
        let cancellation = cancellation.clone();
        self.run(move |service| {
            if cancellation.is_cancelled() {
                return Err(PivError::Cancelled);
            }
            let scan = PivClient::scan_devices()?;
            let (1, [device]) = (scan.device_count(), scan.devices.as_slice()) else {
                return Err(PivError::Changed);
            };
            if device.serial() != serial {
                return Err(PivError::Changed);
            }
            device.use_session(|session| {
                session.create_key(algorithm, service.handler.as_ref(), &cancellation)
            })
        })
        .await
    }

    async fn sign(&self, key: &PivPublicKey, data: &[u8]) -> Result<PivSignature, PivError> {
        let key = key.clone();
        let data = data.to_vec();
        self.run(move |service| {
            let cancellation = ActionId::current()
                .and_then(|id| service.handler.actions.cancellation(id))
                .ok_or(PivError::Cancelled)?;
            if cancellation.is_cancelled() {
                return Err(PivError::Cancelled);
            }
            for device in Self::available_devices()? {
                match device.use_session(|session| {
                    session.sign(&key, &data, service.handler.as_ref(), &cancellation)
                }) {
                    Err(PivError::KeyNotFound) => continue,
                    result => return result,
                }
            }
            Err(PivError::KeyNotFound)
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
