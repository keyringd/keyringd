use crate::{NewPivPin, PivError, PivPin};

/// Synchronous user interaction while a PIV session is open.
/// Return `PivError::Cancelled` if the user declines or dismisses a prompt.
pub trait PivInteractionHandler {
    /// Request the existing PIN. Warn during enrollment if any defaults remain.
    fn request_pin(&self, warn_about_factory_defaults: bool) -> Result<PivPin, PivError>;

    /// Obtain explicit consent to change the shared PIN, PUK and management key.
    fn request_new_pin(&self) -> Result<NewPivPin, PivError>;
}
