use crate::PivReader;
use crate::{PivDeviceSession, PivError};
use std::sync::Arc;

/// Identifies a USB YubiKey without holding a connection open.
pub struct PivDevice {
    reader: Arc<dyn PivReader>,
    serial: u32,
}

impl PivDevice {
    /// Read the serial number and release the connection until the next operation.
    pub fn probe(reader: Arc<dyn PivReader>) -> Result<Self, PivError> {
        let serial = PivDeviceSession::new(reader.open()?)?.read_serial()?;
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
        let mut session = PivDeviceSession::new(self.reader.open()?)?;
        if session.read_serial()? != self.serial {
            return Err(PivError::Changed);
        }
        operation(&mut session)
    }
}
