use crate::text;
use crate::text::PROFILE_SETUP_REGISTRATION_REQUIRED as REGISTRATION_REQUIRED;
use keyringd_core::application::ProfileSetupProgress;
use keyringd_core::service::PivWaitReason;

pub(super) fn piv_wait_message(reason: PivWaitReason) -> (&'static str, &'static str) {
    match reason {
        PivWaitReason::NotConnected => text::SETUP_PIV_NOT_CONNECTED,
        PivWaitReason::Multiple => text::SETUP_PIV_MULTIPLE,
        PivWaitReason::Disabled => text::SETUP_PIV_DISABLED,
        PivWaitReason::Unsupported => text::SETUP_PIV_UNSUPPORTED,
        PivWaitReason::Unavailable => text::SETUP_PIV_UNAVAILABLE,
    }
}

pub fn progress_message(progress: ProfileSetupProgress) -> &'static str {
    match progress {
        ProfileSetupProgress::WaitingForPiv { reason } => piv_wait_message(reason).1,
        ProfileSetupProgress::Starting => text::PROFILE_SETUP_STARTING,
        ProfileSetupProgress::CreatingPasskey => text::PROFILE_SETUP_CREATING_PASSKEY,
        ProfileSetupProgress::DiscoveringPasskey => text::PROFILE_SETUP_DISCOVERING_PASSKEY,
        ProfileSetupProgress::RecoveringPasskeyPublicKey => {
            text::PROFILE_SETUP_RECOVERING_PASSKEY_PUBLIC_KEY
        }
        ProfileSetupProgress::ProvisioningDeviceKey => text::PROFILE_SETUP_PROVISIONING_DEVICE_KEY,
        ProfileSetupProgress::CommittingProfile => text::PROFILE_SETUP_COMMITTING_PROFILE,
    }
}

pub fn completed_description(name: &str) -> String {
    format!(
        "“{name}” is ready. The keyringd agent can now use its Device Key. {REGISTRATION_REQUIRED}"
    )
}
