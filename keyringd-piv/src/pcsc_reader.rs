use crate::{PivError, PivReader};
use yubikit::{platform::pcsc::PcscSmartCardConnection, smartcard::SmartCardConnection};

pub(crate) struct PcscReader(pub(crate) String);

impl PivReader for PcscReader {
    fn open(&self) -> Result<Box<dyn SmartCardConnection + Send>, PivError> {
        // Hold exclusive access across inspection and generation.
        Ok(Box::new(
            PcscSmartCardConnection::new(&self.0, true).map_err(PivError::backend)?,
        ))
    }
}
