use crate::operation_context::OperationContext;
use crate::{
    PivDeviceAvailability, PivDeviceSession, PivError, PivInteractionHandler, PivPublicKey,
    PivSignature, PivWaitReason,
};
use std::time::SystemTime;
use yubikit::{
    core::{Transport, Version},
    management::{Capability, DeviceInfo, ManagementSession, UsbInterface},
    platform::{
        device::{list_devices, scan_usb_devices},
        pcsc::{PcscError, PcscSmartCardConnection, is_reader_usb, list_readers},
    },
};

/// Identifies a USB YubiKey without holding a connection open.
pub struct PivDevice {
    reader: String,
    serial: u32,
}

impl PivDevice {
    /// List connected USB YubiKeys without prompting for a PIN.
    /// Fail if a matching reader cannot be inspected, so the list is never partial.
    pub fn list_devices() -> Result<Vec<Self>, PivError> {
        let mut devices = Vec::new();
        for reader in list_readers().map_err(PivError::backend)? {
            if is_reader_usb(&reader) {
                let serial = PivDeviceSession::open(&reader)?.serial()?;
                devices.push(Self { reader, serial });
            }
        }
        Ok(devices)
    }

    /// Only a successful PIV probe may select the device for enrollment.
    /// Management information is used for diagnostics, never as a substitute for that probe.
    pub fn find_creation_device() -> Result<PivDeviceAvailability, PivError> {
        let readers = match list_readers() {
            Ok(readers) => readers,
            Err(PcscError::Pcsc(pcsc::Error::NoService | pcsc::Error::ServiceStopped)) => vec![],
            Err(error) => return Err(PivError::backend(error)),
        };
        let mut usb = readers.iter().filter(|r| is_reader_usb(r));
        let Some(reader) = usb.next() else {
            return Ok(PivDeviceAvailability::Waiting(Self::diagnose_hid_devices()));
        };
        if usb.next().is_some() {
            return Ok(PivDeviceAvailability::Waiting(PivWaitReason::Multiple));
        }
        Ok(
            match PivDeviceSession::open(reader).and_then(|mut session| session.serial()) {
                Ok(serial) => PivDeviceAvailability::Ready { serial },
                Err(_) => PivDeviceAvailability::Waiting(
                    PcscSmartCardConnection::new(reader, true)
                        .ok()
                        .and_then(|c| ManagementSession::new(c).ok())
                        .and_then(|mut session| session.read_device_info().ok())
                        .map(|info| Self::diagnose_device(&info))
                        .unwrap_or(PivWaitReason::Unavailable),
                ),
            },
        )
    }

    // Disabling PIV can remove the entire smart card interface.
    fn diagnose_hid_devices() -> PivWaitReason {
        let Ok(devices) = list_devices(UsbInterface::OTP | UsbInterface::FIDO) else {
            return PivWaitReason::Unavailable;
        };
        match devices.as_slice() {
            [device] => Self::diagnose_device(device.info()),
            [] => {
                // Windows can enumerate a HID device even when opening it is denied.
                Self::diagnose_unreadable_usb(scan_usb_devices().0.into_keys())
            }
            _ => PivWaitReason::Multiple,
        }
    }

    fn diagnose_unreadable_usb(pids: impl Iterator<Item = u16>) -> PivWaitReason {
        let mut usb = pids.filter(|pid| *pid != 0); // Exclude NFC readers.
        match (usb.next(), usb.next()) {
            (None, _) => PivWaitReason::NotConnected,
            (_, Some(_)) => PivWaitReason::Multiple,
            // Yubico Security Key (FIDO only) and NEO (pre-5.3). A YubiKey
            // with only FIDO enabled can have PID 0x0402, which is ambiguous.
            (Some(0x0120 | 0x0110..=0x0116), _) => PivWaitReason::Unsupported,
            _ => PivWaitReason::Unavailable,
        }
    }

    fn diagnose_device(info: &DeviceInfo) -> PivWaitReason {
        Self::classify_piv_support(
            info.version,
            info.supported_capabilities.get(&Transport::Usb).copied(),
            info.config
                .enabled_capabilities
                .get(&Transport::Usb)
                .copied(),
        )
    }

    fn classify_piv_support(
        version: Version,
        supported: Option<Capability>,
        enabled: Option<Capability>,
    ) -> PivWaitReason {
        if supported.is_some_and(|caps| !caps.contains(Capability::PIV))
            || (version >= Version(1, 0, 0) && version < Version(5, 3, 0))
        {
            PivWaitReason::Unsupported
        } else if supported.is_some_and(|caps| caps.contains(Capability::PIV))
            && enabled.is_some_and(|caps| !caps.contains(Capability::PIV))
        {
            PivWaitReason::Disabled
        } else {
            PivWaitReason::Unavailable
        }
    }

    fn connected_devices() -> Result<Vec<Self>, PivError> {
        let devices = Self::list_devices()?;
        if devices.is_empty() {
            return Err(PivError::Unavailable);
        }
        Ok(devices)
    }

    /// Collect recoverable keys without keeping multiple sessions open.
    pub fn list_keys() -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        let mut keys = Vec::new();
        for device in Self::connected_devices()? {
            keys.extend(device.use_session(PivDeviceSession::list_keys)?);
        }
        Ok(keys)
    }

    /// Prompt only on the device holding the requested public key.
    pub fn sign(
        key: &PivPublicKey,
        data: &[u8],
        handler: &dyn PivInteractionHandler,
    ) -> Result<PivSignature, PivError> {
        OperationContext::run(handler, |context| {
            for device in Self::connected_devices()? {
                match device.use_session(|session| session.sign_in_operation(key, data, context)) {
                    Err(PivError::KeyNotFound) => continue,
                    result => return result,
                }
            }
            Err(PivError::KeyNotFound)
        })
    }

    pub fn use_for_creation<T>(
        expected: u32,
        operation: impl FnOnce(&mut PivDeviceSession) -> Result<T, PivError>,
    ) -> Result<T, PivError> {
        let devices = Self::list_devices()?;
        let [device] = devices.as_slice() else {
            return Err(PivError::Changed);
        };
        if device.serial != expected {
            return Err(PivError::Changed);
        }
        device.use_session(operation)
    }

    /// Open an exclusive connection and check the device before running the callback.
    /// The connection is released when the callback returns, including on error.
    ///
    /// The session cannot escape the callback.
    /// ```compile_fail
    /// use keyringd_piv::{PivDevice, PivDeviceSession, PivError};
    /// fn keep_session(device: &PivDevice) -> Result<&mut PivDeviceSession, PivError> {
    ///     device.use_session(|session| Ok(session))
    /// }
    /// ```
    pub fn use_session<T>(
        &self,
        operation: impl FnOnce(&mut PivDeviceSession) -> Result<T, PivError>,
    ) -> Result<T, PivError> {
        let mut session = PivDeviceSession::open(&self.reader)?;
        if session.serial()? != self.serial {
            return Err(PivError::Changed);
        }
        operation(&mut session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inaccessible_fido_interface_does_not_imply_missing_or_disabled_piv() {
        assert_eq!(
            PivDevice::diagnose_unreadable_usb([0].into_iter()),
            PivWaitReason::NotConnected
        );
        assert_eq!(
            PivDevice::diagnose_unreadable_usb([0x0120].into_iter()),
            PivWaitReason::Unsupported
        );
        assert_eq!(
            PivDevice::diagnose_unreadable_usb([0x0402].into_iter()),
            PivWaitReason::Unavailable
        );
    }

    #[test]
    fn distinguishes_disabled_unsupported_and_inaccessible_usb_piv() {
        let version = Version(5, 3, 0);
        let piv = Some(Capability::PIV);
        let other = Some(Capability(0));
        assert_eq!(
            PivDevice::classify_piv_support(version, piv, other),
            PivWaitReason::Disabled
        );
        assert_eq!(
            PivDevice::classify_piv_support(version, other, other),
            PivWaitReason::Unsupported
        );
        assert_eq!(
            PivDevice::classify_piv_support(Version(5, 2, 9), piv, piv),
            PivWaitReason::Unsupported
        );
        for (version, supported, enabled) in [
            (version, piv, piv),
            (version, None, other),
            (version, piv, None),
            (Version(0, 0, 1), piv, piv),
        ] {
            assert_eq!(
                PivDevice::classify_piv_support(version, supported, enabled),
                PivWaitReason::Unavailable
            );
        }
    }
}
