use super::LinuxUsbConnection;
use crate::authenticator::UsbConnection;
use anyhow::Result;

/// The broker drops the USB/IP attachment when the lease socket closes.
pub struct PivReader(LinuxUsbConnection);
impl PivReader {
    pub fn attach() -> Result<Self> {
        let mut lease =
            LinuxUsbConnection::from_environment(keyringd_test_usbip::UsbIpTarget::Piv)?;
        lease.connect()?;
        Ok(Self(lease))
    }
    pub fn detach(mut self) -> Result<()> {
        self.0.disconnect()
    }
}
