use crate::{PivDeviceSession, PivError};

/// Identifies a USB YubiKey without holding a connection open.
pub struct PivDevice {
    reader: String,
    serial: u32,
}

impl PivDevice {
    pub(crate) fn probe(reader: String) -> Result<Self, PivError> {
        let serial = PivDeviceSession::open(&reader)?.read_serial()?;
        Ok(Self { reader, serial })
    }

    pub fn serial(&self) -> u32 {
        self.serial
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
        if session.read_serial()? != self.serial {
            return Err(PivError::Changed);
        }
        operation(&mut session)
    }
}
