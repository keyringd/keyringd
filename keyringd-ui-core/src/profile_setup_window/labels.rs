use crate::text;
use crate::text::PROFILE_SETUP_REGISTRATION_REQUIRED as REGISTRATION_REQUIRED;
use keyringd_core::application::{PivWaitReason, ProfileSetupProgress};

pub(super) fn piv_wait_message(reason: PivWaitReason) -> (&'static str, &'static str) {
    match reason {
        PivWaitReason::NotConnected => (
            "Connect your YubiKey",
            "Connect a USB YubiKey with PIV enabled to continue.",
        ),
        PivWaitReason::Multiple => (
            "Multiple YubiKeys detected",
            "Unplug all YubiKeys except the one you want to use.",
        ),
        PivWaitReason::Disabled => (
            "PIV is disabled",
            "Enable PIV for USB in Yubico Authenticator, then reconnect your YubiKey.",
        ),
        PivWaitReason::Unsupported => (
            "This key is not compatible",
            "Use a YubiKey that supports PIV and runs firmware 5.3 or later, or go back and choose Passkey.",
        ),
        PivWaitReason::Unavailable => (
            "Cannot access your YubiKey",
            "Close other apps using the key, check that the smart card service is running, then reconnect your YubiKey.",
        ),
    }
}

pub fn progress_message(progress: ProfileSetupProgress) -> &'static str {
    match progress {
        ProfileSetupProgress::WaitingForPiv { reason } => piv_wait_message(reason).1,
        ProfileSetupProgress::CreatingPiv => "Creating your PIV key…",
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
