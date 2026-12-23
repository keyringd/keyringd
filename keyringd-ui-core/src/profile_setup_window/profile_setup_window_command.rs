use keyringd_core::model::ProfileId;

use keyringd_core::application::ProfileSetupRequest;

/// Commands emitted by the profile setup wizard reducer.
pub enum ProfileSetupWindowCommand {
    Start(ProfileSetupRequest),
    SelectRoamingKey(usize),
    ConfigureDeviceKey(keyringd_core::application::DeviceKeySetupConfig),
    CancelOperation,
    CloseWindow,
    OpenTrustEntries(ProfileId),
    UseUsb(keyringd_fido_client::OperationId),
    OperationSettled {
        close_window: bool,
    },
    RespondPin {
        request_id: crate::key_operation::KeyInteractionId,
        command: crate::pin_prompt_window::PinPromptCommand,
    },
    Acknowledge(tokio::sync::oneshot::Sender<()>),
    KeyOperation(crate::key_operation::KeyOperationCommand),
}
