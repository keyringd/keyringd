use keyringd_fido_client::FidoOperationTarget;

/// Where the user creates or recovers the profile's Roaming Key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoamingKeyLocation {
    #[default]
    PhoneOrTablet,
    SecurityKey,
}

impl RoamingKeyLocation {
    pub(crate) fn passkey_target(self) -> FidoOperationTarget {
        match self {
            Self::PhoneOrTablet => FidoOperationTarget::Hybrid,
            Self::SecurityKey => FidoOperationTarget::Usb {
                device_handle: None,
            },
        }
    }
}
