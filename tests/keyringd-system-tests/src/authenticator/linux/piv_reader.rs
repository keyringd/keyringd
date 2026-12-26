use super::LinuxUsbConnection;
use anyhow::{Result, ensure};

/// The broker drops the USB/IP attachment when the lease socket closes.
pub struct PivReader(LinuxUsbConnection);
impl PivReader {
    pub fn attach() -> Result<Self> {
        let mut lease = LinuxUsbConnection::from_environment("piv")?;
        let response = lease.request("attach")?;
        ensure!(response["ccid"].is_string(), "missing CCID reader node");
        Ok(Self(lease))
    }
    pub fn detach(mut self) -> Result<()> {
        self.0.request("detach")?;
        Ok(())
    }
}
