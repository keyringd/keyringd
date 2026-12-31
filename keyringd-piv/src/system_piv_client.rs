use crate::{
    PivClient, PivDevice, PivDeviceScanResult, PivError, PivReader, pcsc_reader::PcscReader,
};
use std::sync::Arc;
use yubikit::{
    core::{Transport, Version},
    device::usb_interfaces_from_pid,
    management::{Capability, DeviceInfo, ManagementSession, UsbInterface},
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
                    Some(info) => Self::record_device_info(result, &info),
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
            Some(info) => Self::record_device_info(result, &info),
            None => Self::record_usb_pid(result, device.pid),
        }
    }

    fn record_device_info(result: &mut PivDeviceScanResult, info: &DeviceInfo) {
        Self::record_piv_support(
            result,
            info.version,
            info.supported_capabilities.get(&Transport::Usb).copied(),
            info.config
                .enabled_capabilities
                .get(&Transport::Usb)
                .copied(),
        );
    }

    fn record_usb_pid(result: &mut PivDeviceScanResult, pid: u16) {
        match pid {
            // FIDO-only Security Key or NEO (pre-5.3).
            0x0120 | 0x0110..=0x0116 => result.unsupported += 1,
            // A YubiKey with only FIDO enabled can have PID 0x0402.
            _ => result.unavailable += 1,
        }
    }

    fn record_piv_support(
        result: &mut PivDeviceScanResult,
        version: Version,
        supported: Option<Capability>,
        enabled: Option<Capability>,
    ) {
        if supported.is_some_and(|caps| !caps.contains(Capability::PIV))
            || (version >= Version(1, 0, 0) && version < Version(5, 3, 0))
        {
            result.unsupported += 1;
        } else if supported.is_some_and(|caps| caps.contains(Capability::PIV))
            && enabled.is_some_and(|caps| !caps.contains(Capability::PIV))
        {
            result.disabled += 1;
        } else {
            result.unavailable += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inaccessible_fido_interface_does_not_imply_missing_or_disabled_piv() {
        let mut result = PivDeviceScanResult::default();
        SystemPivClient::record_usb_pid(&mut result, 0x0120);
        assert_eq!(result.unsupported, 1);
        SystemPivClient::record_usb_pid(&mut result, 0x0402);
        assert_eq!(result.unavailable, 1);
    }

    #[test]
    fn distinguishes_disabled_unsupported_and_inaccessible_usb_piv() {
        let version = Version(5, 3, 0);
        let piv = Some(Capability::PIV);
        let other = Some(Capability(0));
        let mut result = PivDeviceScanResult::default();
        SystemPivClient::record_piv_support(&mut result, version, piv, other);
        assert_eq!(result.disabled, 1);
        SystemPivClient::record_piv_support(&mut result, version, other, other);
        SystemPivClient::record_piv_support(&mut result, Version(5, 2, 9), piv, piv);
        assert_eq!(result.unsupported, 2);
        for (version, supported, enabled) in [
            (version, piv, piv),
            (version, None, other),
            (version, piv, None),
            (Version(0, 0, 1), piv, piv),
        ] {
            SystemPivClient::record_piv_support(&mut result, version, supported, enabled);
        }
        assert_eq!(result.unavailable, 4);
        assert_eq!(result.device_count(), 7);
    }
}
