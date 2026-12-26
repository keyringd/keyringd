use crate::{PivDevice, PivDeviceScanResult, PivError};
use yubikit::{
    core::{Transport, Version},
    device::usb_interfaces_from_pid,
    management::{Capability, DeviceInfo, ManagementSession, UsbInterface},
    platform::{
        hidapi::{FidoDeviceInfo, HidFidoConnection, list_fido_devices},
        pcsc::{PcscError, PcscSmartCardConnection, is_reader_usb, list_readers},
    },
};

/// Entry point for USB PIV device discovery.
pub struct PivClient;

#[cfg(feature = "test-support")]
type TestReader = dyn Fn() -> Result<Box<dyn yubikit::smartcard::SmartCardConnection + Send>, PivError>
    + Send
    + Sync;

#[cfg(feature = "test-support")]
pub(crate) static TEST_READER: std::sync::OnceLock<Box<TestReader>> = std::sync::OnceLock::new();

impl PivClient {
    /// Isolate a dedicated system-test process from the host's physical readers.
    #[cfg(feature = "test-support")]
    pub fn install_test_reader(
        reader: impl Fn() -> Result<Box<dyn yubikit::smartcard::SmartCardConnection + Send>, PivError>
        + Send
        + Sync
        + 'static,
    ) {
        assert!(
            TEST_READER.set(Box::new(reader)).is_ok(),
            "test reader already installed"
        );
    }

    /// Scan USB YubiKeys without prompting for a PIN.
    /// A failed probe affects only that device.
    pub fn scan_devices() -> Result<PivDeviceScanResult, PivError> {
        #[cfg(feature = "test-support")]
        if TEST_READER.get().is_some() {
            return Ok(PivDeviceScanResult {
                devices: vec![PivDevice::probe("Test CCID reader".into())?],
                ..Default::default()
            });
        }
        let readers = match list_readers() {
            Ok(readers) => readers,
            Err(PcscError::Pcsc(pcsc::Error::NoService | pcsc::Error::ServiceStopped)) => vec![],
            Err(error) => return Err(PivError::backend(error)),
        };
        let mut result = PivDeviceScanResult::default();
        for reader in readers.into_iter().filter(|reader| is_reader_usb(reader)) {
            Self::probe_reader(reader, &mut result);
        }
        Self::scan_fido_devices(&mut result);
        Ok(result)
    }

    fn probe_reader(reader: String, result: &mut PivDeviceScanResult) {
        match PivDevice::probe(reader.clone()) {
            Ok(device) => result.devices.push(device),
            Err(PivError::UnsupportedFirmware) => result.unsupported += 1,
            Err(_) => {
                let info = PcscSmartCardConnection::new(&reader, true)
                    .ok()
                    .and_then(|c| ManagementSession::new(c).ok())
                    .and_then(|mut session| session.read_device_info().ok());
                match info {
                    Some(info) => Self::diagnose_device(&info, result),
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

    fn diagnose_device(info: &DeviceInfo, result: &mut PivDeviceScanResult) {
        Self::classify_piv_support(
            info.version,
            info.supported_capabilities.get(&Transport::Usb).copied(),
            info.config
                .enabled_capabilities
                .get(&Transport::Usb)
                .copied(),
            result,
        );
    }

    fn probe_fido(device: &FidoDeviceInfo, result: &mut PivDeviceScanResult) {
        let info = HidFidoConnection::open(device)
            .ok()
            .and_then(|c| ManagementSession::new_fido(c).ok())
            .and_then(|mut session| session.read_device_info().ok());
        match info {
            Some(info) => Self::diagnose_device(&info, result),
            None => Self::classify_usb_pid(device.pid, result),
        }
    }

    fn classify_usb_pid(pid: u16, result: &mut PivDeviceScanResult) {
        match pid {
            // FIDO-only Security Key or NEO (pre-5.3).
            0x0120 | 0x0110..=0x0116 => result.unsupported += 1,
            // A YubiKey with only FIDO enabled can have PID 0x0402.
            _ => result.unavailable += 1,
        }
    }

    fn classify_piv_support(
        version: Version,
        supported: Option<Capability>,
        enabled: Option<Capability>,
        result: &mut PivDeviceScanResult,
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
        PivClient::classify_usb_pid(0x0120, &mut result);
        assert_eq!(result.unsupported, 1);
        PivClient::classify_usb_pid(0x0402, &mut result);
        assert_eq!(result.unavailable, 1);
    }

    #[test]
    fn distinguishes_disabled_unsupported_and_inaccessible_usb_piv() {
        let version = Version(5, 3, 0);
        let piv = Some(Capability::PIV);
        let other = Some(Capability(0));
        let mut result = PivDeviceScanResult::default();
        PivClient::classify_piv_support(version, piv, other, &mut result);
        assert_eq!(result.disabled, 1);
        PivClient::classify_piv_support(version, other, other, &mut result);
        PivClient::classify_piv_support(Version(5, 2, 9), piv, piv, &mut result);
        assert_eq!(result.unsupported, 2);
        for (version, supported, enabled) in [
            (version, piv, piv),
            (version, None, other),
            (version, piv, None),
            (Version(0, 0, 1), piv, piv),
        ] {
            PivClient::classify_piv_support(version, supported, enabled, &mut result);
        }
        assert_eq!(result.unavailable, 4);
        assert_eq!(result.device_count(), 7);
    }
}
