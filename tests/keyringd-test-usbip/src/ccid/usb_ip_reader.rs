use super::usb_ip_ccid_connection::UsbIpCcidConnection;
use crate::usbip::protocol::UsbIpDeviceRecord;
use keyringd_piv::{PivError, PivReader};
use tokio::runtime::Handle;
use yubikit::smartcard::SmartCardConnection;

pub(super) struct UsbIpReader {
    pub(super) runtime: Handle,
    pub(super) device: UsbIpDeviceRecord,
}

impl PivReader for UsbIpReader {
    fn open(&self) -> Result<Box<dyn SmartCardConnection + Send>, PivError> {
        let connection = UsbIpCcidConnection::open(self.runtime.clone(), &self.device)
            .map_err(|e| PivError::Backend(e.into()))?;
        Ok(Box::new(connection))
    }
}
