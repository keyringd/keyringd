use crate::VirtualYubiKey;
use anyhow::Result;
use keyringd_test_usbip_server::Server;
use std::sync::Arc;

/// The virtual reader survives application restarts within one scenario.
pub struct VirtualPivReader(Server);

impl VirtualPivReader {
    pub const SERIAL: u32 = 66_871_234;
    pub const BUS_ID: &'static str = "1-1";

    pub fn attach() -> Result<Self> {
        let server = Server::start()?;
        server.attach(1, Arc::new(VirtualYubiKey::new(Self::SERIAL)))?;
        Ok(Self(server))
    }

    pub fn address(&self) -> std::net::SocketAddr {
        self.0.address()
    }

    pub fn detach(self) -> Result<()> {
        anyhow::ensure!(self.0.detach(1), "virtual reader already detached");
        Ok(())
    }
}
