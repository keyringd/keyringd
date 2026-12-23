use super::{HybridPrompt, RoamingKeySelection};
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use crate::security_key_window::AuthenticatorPromptStage;
use keyringd_fido::AuthenticatorTransport;

/// Content shown while setup runs. Replacing it also discards the previous input's routing ID.
#[derive(Clone, PartialEq, Default)]
pub enum ProfileSetupPrompt {
    #[default]
    Hidden,
    Hybrid(HybridPrompt),
    SecurityKeyActivationPending {
        fallback: HybridPrompt,
    },
    Authenticator {
        transport: AuthenticatorTransport,
        stage: AuthenticatorPromptStage,
    },
    Pin {
        request_id: crate::key_operation::KeyInteractionId,
        request: SecurityKeyPinPrompt,
    },
    Preparing,
    RoamingKeySelection(RoamingKeySelection),
    Cancelling {
        close_window: bool,
    },
}
