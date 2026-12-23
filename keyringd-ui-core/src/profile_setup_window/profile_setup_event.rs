use super::PasskeyNotFoundChoice;
use keyringd_core::application::RoamingKeyChoice;

/// Repeatable input from the setup window controls.
#[derive(Clone)]
pub enum ProfileSetupEvent {
    NameChanged(String),
    SignatureSettingsRequested,
    SignatureChoiceChanged(usize),
    SignatureSettingsApplied,
    SignatureSettingsCancelled,
    RoamingKeyChanged(RoamingKeyChoice),
    UsbMethodSelected(super::UsbKeyMethod),
    LocationChanged(keyringd_core::application::RoamingKeyLocation),
    LocalAuthenticationToggled,
    SetupRequested,
    BackToSetup,
    BackRequested,
    PasskeyNotFoundChoiceChanged(PasskeyNotFoundChoice),
    PasskeyNotFoundChoiceConfirmed,
    CredentialChoiceChanged(usize),
    CredentialSelectionConfirmed,
    PinCompleted {
        request_id: crate::key_operation::KeyInteractionId,
        command: crate::pin_prompt_window::PinPromptCommand,
    },
    UseSecurityKeyRequested(keyringd_fido_client::OperationId),
    ShowTrustEntries,
    Dismissed,
}
