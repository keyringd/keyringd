use super::{HybridPrompt, PasskeyCredentialSelection};
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use crate::security_key_window::AuthenticatorPromptStage;
use keyringd_fido::AuthenticatorTransport;
use keyringd_fido_client::InteractionId;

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
        request_id: InteractionId,
        request: SecurityKeyPinPrompt,
    },
    Preparing,
    CredentialSelection(PasskeyCredentialSelection),
    Cancelling {
        close_window: bool,
    },
}
