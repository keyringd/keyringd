use crate::{PivClient, PivDevice, PivReader, pcsc_reader::PcscReader};
use crate::{PivDeviceScanResult, PivError};
use std::sync::Arc;
use yubikit::{
    device::usb_interfaces_from_pid,
    management::{ManagementSession, UsbInterface},
    platform::{
        hidapi::{FidoDeviceInfo, HidFidoConnection, list_fido_devices},
        pcsc::{PcscError, is_reader_usb, list_readers},
    },
};

/// Discover USB YubiKeys using PC/SC and diagnose inaccessible devices via FIDO HID.
pub struct SystemPivClient;

impl PivClient for SystemPivClient {
    fn scan_devices(&self) -> Result<PivDeviceScanResult, PivError> {
        let mut result = PivDeviceScanResult::default();
        Self::scan_pcsc_readers(&mut result)?;
        Self::scan_fido_devices(&mut result);
        Ok(result)
    }
}

impl SystemPivClient {
    fn scan_pcsc_readers(result: &mut PivDeviceScanResult) -> Result<(), PivError> {
        let readers = match list_readers() {
            Ok(readers) => readers,
            Err(PcscError::Pcsc(pcsc::Error::NoService | pcsc::Error::ServiceStopped)) => vec![],
            Err(error) => return Err(PivError::backend(error)),
        };
        for name in readers.into_iter().filter(|name| is_reader_usb(name)) {
            Self::probe_reader(Arc::new(PcscReader(name)), result);
        }
        Ok(())
    }

    fn probe_reader(reader: Arc<dyn PivReader>, result: &mut PivDeviceScanResult) {
        match PivDevice::probe(reader.clone()) {
            Ok(device) => result.devices.push(device),
            Err(PivError::UnsupportedFirmware) => result.unsupported += 1,
            Err(_) => {
                let info = reader
                    .open()
                    .ok()
                    .and_then(|c| ManagementSession::new(c).ok())
                    .and_then(|mut session| session.read_device_info().ok());
                match info {
                    Some(info) => result.record_device_info(&info),
                    None => result.unavailable += 1,
                }
            }
        }
    }

    fn scan_fido_devices(result: &mut PivDeviceScanResult) {
        let readers = result.device_count();
        let mut ccid_devices: usize = 0;
        for device in list_fido_devices().unwrap_or_default() {
            // PC/SC reader names cannot reliably be matched to individual USB devices.
            if readers > 0 && usb_interfaces_from_pid(device.pid).contains(UsbInterface::CCID) {
                ccid_devices += 1;
            } else {
                Self::probe_fido(&device, result);
            }
        }
        result.unavailable += ccid_devices.saturating_sub(readers);
    }

    fn probe_fido(device: &FidoDeviceInfo, result: &mut PivDeviceScanResult) {
        let info = HidFidoConnection::open(device)
            .ok()
            .and_then(|c| ManagementSession::new_fido(c).ok())
            .and_then(|mut session| session.read_device_info().ok());
        match info {
            Some(info) => result.record_device_info(&info),
            None => result.record_usb_pid(device.pid),
        }
    }
}
