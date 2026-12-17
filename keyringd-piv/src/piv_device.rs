use crate::{PivDeviceSession, PivError};
use yubikit::platform::pcsc::{is_reader_usb, list_readers};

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

    /// Require exactly one usable USB device for key creation.
    pub fn creation_device() -> Result<u32, crate::PivWaitReason> {
        crate::piv_discovery::creation_device()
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
