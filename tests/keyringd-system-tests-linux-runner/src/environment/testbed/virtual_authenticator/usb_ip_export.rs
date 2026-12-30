use anyhow::Result;
use keyringd_test_piv::VirtualPivReader;
use keyringd_test_usbip::{UsbIpTarget, authenticator_server::client::AuthenticatorServerClient};

/// Keep the export alive for the lease, including across kernel detach/reattach.
pub(super) enum UsbIpExport {
    Hid { bus_id: String },
    Ccid(VirtualPivReader),
}

impl UsbIpExport {
    pub(super) fn resolve(target: &UsbIpTarget, control_url: &str) -> Result<Self> {
        match target {
            UsbIpTarget::Fido(id) => {
                let client = AuthenticatorServerClient::from_endpoint(control_url)?;
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                let info = runtime.block_on(client.authenticator(id)?.info())?;
                Ok(Self::Hid {
                    bus_id: info.bus_id,
                })
            }
            UsbIpTarget::Piv => Ok(Self::Ccid(VirtualPivReader::attach()?)),
        }
    }

    pub(super) fn port(&self) -> u16 {
        match self {
            Self::Hid { .. } => 3240,
            Self::Ccid(reader) => reader.address().port(),
        }
    }

    pub(super) fn bus_id(&self) -> &str {
        match self {
            Self::Hid { bus_id } => bus_id,
            Self::Ccid(_) => VirtualPivReader::BUS_ID,
        }
    }
}
