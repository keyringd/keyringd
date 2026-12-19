use super::KeyOperationCoordinator;
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use keyringd_core::application::{ActionId, ApplicationError, PivPrompt};
use keyringd_fido_client::{InteractionId, OperationId};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use zeroize::Zeroizing;

impl KeyOperationCoordinator {
    pub fn piv(self: &Arc<Self>) -> Arc<dyn keyringd_core::service::PivService> {
        let coordinator = Arc::downgrade(self);
        Arc::new(keyringd_piv::DesktopPiv::new(move |_serial, request| {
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
            let prompt = match request {
                PivPrompt::SetUp => SecurityKeyPinPrompt::NewPiv,
                PivPrompt::ManagementKey { digits } => SecurityKeyPinPrompt::Piv {
                    reason: format!(
                        "Enter your YubiKey’s {digits}-digit hexadecimal management key to create the PIV key."
                    ),
                    management_digits: Some(digits),
                },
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
                    SecurityKeyPinPrompt::Piv {
                        reason,
                        management_digits: None,
                    }
                }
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
        }))
    }
}
