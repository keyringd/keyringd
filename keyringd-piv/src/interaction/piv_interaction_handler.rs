use crate::{NewPinInteraction, PinInteraction, PivError, PivPin};

/// Synchronous user interaction while a PIV session is open.
/// Return `PivError::Cancelled` if the user declines or dismisses a prompt.
pub trait PivInteractionHandler {
    /// Request the existing PIN. Warn during enrollment if any defaults remain.
    fn request_pin(&self, request: PinInteraction) -> Result<PivPin, PivError>;

    /// Obtain explicit consent to change the shared PIN, PUK and management key.
    /// The handler must validate the confirmed value for use as both PIN and PUK.
    fn request_new_pin(&self, request: NewPinInteraction) -> Result<PivPin, PivError>;
}
