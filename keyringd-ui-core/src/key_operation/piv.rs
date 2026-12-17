use super::KeyOperationCoordinator;
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use keyringd_core::application::{ActionId, ApplicationError};
use keyringd_fido_client::{InteractionId, OperationId};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use zeroize::Zeroizing;

impl KeyOperationCoordinator {
    pub fn piv(self: &Arc<Self>) -> Arc<dyn keyringd_core::service::PivService> {
        let coordinator = Arc::downgrade(self);
        Arc::new(keyringd_piv::DesktopPiv::new(
            move |serial, management_digits| {
                let coordinator = coordinator
                    .upgrade()
                    .ok_or(ApplicationError::OperationCanceled)?;
                let action = ActionId::current().ok_or(ApplicationError::OperationCanceled)?;
                let cancellation = coordinator
                    .actions
                    .cancellation(action)
                    .ok_or(ApplicationError::OperationCanceled)?;
                static NEXT: AtomicU64 = AtomicU64::new(1);
                let id = InteractionId::new(
                    OperationId::new(u64::MAX),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                );
                let reason = match management_digits {
                    Some(n) => format!(
                        "YubiKey {serial} has no PIN-protected management key. Enter its {n}-digit hexadecimal management key to create the PIV key."
                    ),
                    None => format!(
                        "Enter the PIV PIN for YubiKey {serial}, then touch the key when it flashes."
                    ),
                };
                let prompt = SecurityKeyPinPrompt::Piv {
                    reason,
                    management_digits,
                };
                let value = tokio::runtime::Handle::current().block_on(async {
                    tokio::select! {
                        biased;
                        _ = cancellation.cancelled() => None,
                        result = coordinator.request_session_pin(action, id, prompt) => result.ok().flatten(),
                    }
                });
                value
                    .map(Zeroizing::new)
                    .ok_or_else(|| ApplicationError::OperationCanceled.into())
            },
        ))
    }
}
