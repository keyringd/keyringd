use super::KeyOperationCoordinator;
use keyringd_core::{
    execution::ExecutionId,
    service::{PivKeyCreationResult, PivService, PivWaitReason},
};
use keyringd_piv::{
    PivClient, PivDevice, PivDeviceSession, PivError, PivKeyAlgorithm, PivPublicKey, PivSignature,
};
use std::{sync::Arc, time::SystemTime};
use tokio_util::sync::CancellationToken;

pub struct InteractivePivService {
    piv_client: Arc<dyn PivClient>,
    key_operation_coordinator: Arc<KeyOperationCoordinator>,
}

impl InteractivePivService {
    pub fn new(
        piv_client: impl PivClient + 'static,
        key_operation_coordinator: Arc<KeyOperationCoordinator>,
    ) -> Self {
        Self {
            piv_client: Arc::new(piv_client),
            key_operation_coordinator,
        }
    }

    fn available_devices(piv_client: &dyn PivClient) -> Result<Vec<PivDevice>, PivError> {
        let devices = piv_client.scan_devices()?.devices;
        if devices.is_empty() {
            return Err(PivError::Unavailable);
        }
        Ok(devices)
    }

    // PC/SC calls block. Keep the action and execution available for PIN prompts.
    async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(
            &dyn PivClient,
            &KeyOperationCoordinator,
            &CancellationToken,
        ) -> Result<T, PivError>
        + Send
        + 'static,
    ) -> Result<T, PivError> {
        let id = ExecutionId::current().expect("PIV operation requires an active execution");
        let piv_client = Arc::clone(&self.piv_client);
        let key_operation_coordinator = Arc::clone(&self.key_operation_coordinator);
        let cancellation = key_operation_coordinator
            .actions
            .cancellation(id.action_id())
            .ok_or(PivError::Cancelled)?;
        tokio::task::spawn_blocking(move || {
            id.sync_scope(|| {
                if cancellation.is_cancelled() {
                    return Err(PivError::Cancelled);
                }
                operation(
                    piv_client.as_ref(),
                    &key_operation_coordinator,
                    &cancellation,
                )
            })
        })
        .await
        .map_err(|e| PivError::Backend(e.into()))?
    }
}

impl PivService for InteractivePivService {
    async fn try_create_key(
        &self,
        algorithm: PivKeyAlgorithm,
    ) -> Result<PivKeyCreationResult, PivError> {
        self.run(move |piv_client, key_operation_coordinator, cancellation| {
            let scan = piv_client.scan_devices()?;
            let reason = match (scan.device_count(), scan.devices.as_slice()) {
                (0, _) => PivWaitReason::NotConnected,
                (1, [device]) => {
                    if cancellation.is_cancelled() {
                        return Err(PivError::Cancelled);
                    }
                    return device
                        .use_session(|session| {
                            session.create_key(algorithm, key_operation_coordinator, cancellation)
                        })
                        .map(PivKeyCreationResult::Created);
                }
                (1, _) if scan.disabled == 1 => PivWaitReason::Disabled,
                (1, _) if scan.unsupported == 1 => PivWaitReason::Unsupported,
                (1, _) => PivWaitReason::Unavailable,
                _ => PivWaitReason::Multiple,
            };
            Ok(PivKeyCreationResult::Waiting(reason))
        })
        .await
    }

    async fn list_keys(&self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        self.run(|piv_client, _, cancellation| {
            let mut keys = Vec::new();
            for device in Self::available_devices(piv_client)? {
                if cancellation.is_cancelled() {
                    return Err(PivError::Cancelled);
                }
                keys.extend(device.use_session(PivDeviceSession::list_keys)?);
            }
            Ok(keys)
        })
        .await
    }
    async fn sign(&self, key: &PivPublicKey, data: &[u8]) -> Result<PivSignature, PivError> {
        let key = key.clone();
        let data = data.to_vec();
        self.run(move |piv_client, key_operation_coordinator, cancellation| {
            for device in Self::available_devices(piv_client)? {
                match device.use_session(|session| {
                    session.sign(&key, &data, key_operation_coordinator, cancellation)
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
                        let (key_operation_coordinator, _standalone) = KeyOperationCoordinator::channel();
                        let mut action = key_operation_coordinator.begin_profile_setup(RoamingKeyChoice::Existing);
                        let id = action.id();
                        let cancel = action.cancellation_token();
                        let mut events = action.take_events();
                        let service = InteractivePivService::new(keyringd_piv::SystemPivClient, key_operation_coordinator);
                        let interaction = keyringd_piv::InteractionId::new(keyringd_piv::OperationId::new(7), 1);
                        let request = keyringd_piv::PinInteraction::new(interaction, false);
                        let worker = tokio::spawn(action.run(async move {
                            ExecutionId::generate().scope(service.run(move |_, key_operation_coordinator, _| key_operation_coordinator.request_pin(request))).await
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
