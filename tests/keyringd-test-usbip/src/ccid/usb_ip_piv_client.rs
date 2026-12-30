use super::usb_ip_reader::UsbIpReader;
use crate::usbip::protocol::management;
use keyringd_piv::{PivClient, PivDevice, PivDeviceScanResult, PivError};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::runtime::Handle;

/// Only enumerate the local server assigned to the scenario.
pub struct UsbIpPivClient {
    runtime: Handle,
    address: Option<SocketAddr>,
}

impl UsbIpPivClient {
    pub fn new(runtime: Handle, address: Option<SocketAddr>) -> anyhow::Result<Self> {
        anyhow::ensure!(
            address.is_none_or(|a| a.ip().is_loopback()),
            "expected a local test reader"
        );
        Ok(Self { runtime, address })
    }
}

impl PivClient for UsbIpPivClient {
    fn scan_devices(&self) -> Result<PivDeviceScanResult, PivError> {
        let mut result = PivDeviceScanResult::default();
        let Some(address) = self.address else {
            return Ok(result);
        };
        let devices = self
            .runtime
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(5), management::enumerate(address, 0x0b))
                    .await
            })
            .map_err(|e| PivError::Backend(e.into()))?
            .map_err(|e| PivError::Backend(e.into()))?;
        for device in devices {
            let usb_ip_reader = Arc::new(UsbIpReader {
                runtime: self.runtime.clone(),
                device,
            });
            match PivDevice::probe(usb_ip_reader) {
                Ok(piv_device) => result.devices.push(piv_device),
                Err(PivError::UnsupportedFirmware) => result.unsupported += 1,
                Err(_) => result.unavailable += 1,
            }
        }
        Ok(result)
    }
}
