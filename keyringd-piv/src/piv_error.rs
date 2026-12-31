use yubikit::piv::PivError as YubiKitError;

#[derive(Debug, thiserror::Error)]
pub enum PivError {
    #[error("PIV operation cancelled")]
    Cancelled,
    #[error("no PIV device connected")]
    NotConnected,
    #[error("PIV is disabled over USB")]
    Disabled,
    #[error("the connected key does not support PIV")]
    Unsupported,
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
    Management(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("PIV credential state changed")]
    SettingsChanged,
    #[error("PIV PUK blocked")]
    PukBlocked,
    #[error("PIVMAN storage failed")]
    Storage(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("PIV credential update interrupted")]
    SetupInterrupted(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("PIV management key update interrupted")]
    ProtectionInterrupted(#[source] Box<dyn std::error::Error + Send + Sync>),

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
