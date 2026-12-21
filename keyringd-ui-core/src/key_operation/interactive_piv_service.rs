use super::KeyOperationCoordinator;
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use keyringd_core::{
    application::ActionId,
    execution::ExecutionId,
    service::{PivDeviceDiscovery, PivService, PivSetupService},
};
use keyringd_fido_client::{InteractionId, OperationId};
use keyringd_piv::{
    PivDevice, PivError, PivKeyAlgorithm, PivPin, PivPrompt, PivPublicKey, PivSignature,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

#[derive(Clone)]
pub struct InteractivePivService {
    handler: Arc<KeyOperationCoordinator>,
}

impl InteractivePivService {
    pub fn new(handler: Arc<KeyOperationCoordinator>) -> Self {
        Self { handler }
    }

    fn request_pin_input(&self, request: PivPrompt) -> Result<Zeroizing<String>, PivError> {
        let action = ActionId::current().ok_or(PivError::Cancelled)?;
        let cancellation = self
            .handler
            .actions
            .cancellation(action)
            .ok_or(PivError::Cancelled)?;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = InteractionId::new(
            OperationId::new(u64::MAX),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let prompt = match request {
            PivPrompt::SetUp => SecurityKeyPinPrompt::NewPiv,
            PivPrompt::Pin {
                default_pin,
                default_puk,
                default_management,
            } => {
                let mut reason = String::from(
                    "Enter the PIV PIN for your YubiKey, then touch it when it flashes.",
                );
                if default_pin || default_puk || default_management {
                    reason.push_str(" Some PIV credentials still use factory defaults. You can change them in Yubico Authenticator.");
                }
                SecurityKeyPinPrompt::Piv { reason }
            }
        };
        tokio::runtime::Handle::current().block_on(async {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => Err(PivError::Cancelled),
                result = self.handler.request_session_pin(action, id, prompt) => {
                    result.ok().flatten().map(Zeroizing::new).ok_or(PivError::Cancelled)
                }
            }
        })
    }

    fn prompt_pin(&self) -> Result<PivPin, PivError> {
        PivPin::new(&self.request_pin_input(PivPrompt::Pin {
            default_pin: false,
            default_puk: false,
            default_management: false,
        })?)
        .map_err(|e| PivError::Backend(e.into()))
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
        self.run(move |service| {
            for device in PivDevice::list_devices()? {
                match device
                    .use_session(|session| session.sign(&key, &data, || service.prompt_pin()))
                {
                    Err(PivError::KeyNotFound) => continue,
                    result => return result,
                }
            }
            Err(PivError::Changed)
        })
        .await
    }
}

impl PivSetupService for InteractivePivService {
    async fn creation_device(&self) -> Result<PivDeviceDiscovery, PivError> {
        self.run(|_| {
            Ok(match PivDevice::creation_device() {
                Ok(serial) => PivDeviceDiscovery::Ready { serial },
                Err(reason) => PivDeviceDiscovery::Waiting(reason),
            })
        })
        .await
    }
    async fn recovery_candidates(&self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        self.run(|_| {
            let mut candidates = Vec::new();
            let devices = PivDevice::list_devices()?;
            if devices.is_empty() {
                return Err(PivError::Unavailable);
            }
            for device in devices {
                candidates.extend(device.use_session(|session| session.recovery_candidates())?);
            }
            Ok(candidates)
        })
        .await
    }
    async fn create(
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
                session.create_for_profile(
                    algorithm,
                    |request| service.request_pin_input(request),
                    check,
                )
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_operation::KeyOperationEvent;
    use keyringd_core::application::RoamingKeyChoice;

    keyringd_testkit::scenario! {
        group "InteractivePivService" {
            case "A blocking PIV worker prompts through the initiating action" {
                async: tokio;
                timeout: std::time::Duration::from_secs(10);
                verify "deliver the PIN prompt and stop waiting when setup is cancelled" {
                    let (handler, _standalone) = KeyOperationCoordinator::channel();
                    let mut action = handler.begin_profile_setup(RoamingKeyChoice::Existing);
                    let id = action.id();
                    let cancel = action.cancellation_token();
                    let mut events = action.take_events();
                    let service = InteractivePivService::new(handler);
                    let worker = tokio::spawn(action.run(async move {
                        ExecutionId::generate().scope(service.run(|service| service.prompt_pin())).await
                    }));
                    let Some((recipient, KeyOperationEvent::PinRequested { prompt, response, .. })) =
                        events.receive().await else { panic!("expected a PIV PIN prompt") };
                    assert_eq!(recipient, id);
                    assert!(matches!(prompt, SecurityKeyPinPrompt::Piv { .. }));
                    cancel.cancel();
                    assert!(matches!(worker.await.unwrap(), Err(PivError::Cancelled)));
                    drop(response);
                }
            }
        }
    }
}
