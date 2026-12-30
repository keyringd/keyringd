use crate::PivError;
use yubikit::smartcard::SmartCardConnection;

/// A reader that can be reopened. A device can change between connections.
pub trait PivReader: Send + Sync {
    fn open(&self) -> Result<Box<dyn SmartCardConnection + Send>, PivError>;
}
