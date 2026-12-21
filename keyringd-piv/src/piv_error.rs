use yubikit::piv::PivError as YubiKitError;

#[derive(Debug, thiserror::Error)]
pub enum PivError {
    #[error("PIV operation cancelled")]
    Cancelled,
    #[error("PIV is unavailable")]
    Unavailable,
    #[error("PIV slot metadata requires firmware 5.3 or later")]
    UnsupportedFirmware,
    #[error("the selected YubiKey or key changed")]
    Changed,
    #[error("PIV key not found")]
    KeyNotFound,
    #[error("incorrect PIV PIN, {0} attempts remaining")]
    InvalidPin(u32),
    #[error("PIV PIN blocked")]
    PinBlocked,
    #[error("a PIN-protected management key is required")]
    PinProtectionRequired,
    #[error("could not authenticate the PIV management key")]
    Management,
    #[error("PIV settings changed. Reconnect your YubiKey and try again.")]
    SettingsChanged,
    #[error("The PUK is blocked. Review your PIV settings in Yubico Authenticator.")]
    PukBlocked,
    #[error(
        "Could not safely store a management key. Check your PIV settings in Yubico Authenticator."
    )]
    Storage,
    #[error(
        "PIV setup was interrupted. The PIN or PUK may have changed. Check your YubiKey before trying again. No SSH key was created."
    )]
    SetupInterrupted,
    #[error(
        "The new PIN and PUK are set, but management key setup could not be confirmed. Check your YubiKey before trying again. No SSH key was created."
    )]
    ProtectionInterrupted,

    #[error("no confirmed empty retired PIV slot")]
    NoEmptySlot,
    #[error("could not confirm key generation in slot {slot:02X}")]
    GenerationUnconfirmed {
        slot: u8,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("key generated in slot {slot:02X} but certificate setup failed")]
    CertificateSetup {
        slot: u8,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("invalid PIV signature encoding")]
    InvalidSignature(#[source] ecdsa::Error),
    #[error("PIV backend failed")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl PivError {
    pub(crate) fn backend(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Backend(error.into())
    }
}

impl From<YubiKitError> for PivError {
    fn from(error: YubiKitError) -> Self {
        match error {
            YubiKitError::InvalidPin(0) => Self::PinBlocked,
            YubiKitError::InvalidPin(remaining) => Self::InvalidPin(remaining),
            other => Self::backend(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "PIV errors" {
            case "A PIN is rejected" {
                verify "preserve retries and distinguish a blocked PIN" {
                    assert!(matches!(PivError::from(YubiKitError::InvalidPin(2)), PivError::InvalidPin(2)));
                    assert!(matches!(PivError::from(YubiKitError::InvalidPin(0)), PivError::PinBlocked));
                }
            }
        }
    }
}
