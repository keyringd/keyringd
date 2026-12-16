use keyringd_fido_client::FidoOperationTarget;

/// Initial route for the entire setup, including certificate issuance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasskeyTransport {
    #[default]
    Automatic,
    Hybrid,
    Usb,
}

impl From<PasskeyTransport> for FidoOperationTarget {
    fn from(transport: PasskeyTransport) -> Self {
        match transport {
            PasskeyTransport::Automatic => Self::Unselected,
            PasskeyTransport::Hybrid => Self::Hybrid,
            PasskeyTransport::Usb => Self::Usb {
                device_handle: None,
            },
        }
    }
}
