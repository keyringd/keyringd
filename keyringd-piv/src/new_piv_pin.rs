use crate::{NewPivPinError, PivPin};

/// A PIN suitable for setting both a new PIN and PUK.
pub struct NewPivPin(PivPin);

impl NewPivPin {
    pub fn new(value: &str) -> Result<Self, NewPivPinError> {
        Self::validate(value)?;
        PivPin::new(value)
            .map(Self)
            .map_err(|_| NewPivPinError::InvalidFormat)
    }

    pub(crate) fn as_pin(&self) -> &PivPin {
        &self.0
    }

    pub(crate) fn into_pin(self) -> PivPin {
        self.0
    }

    pub fn validate(value: &str) -> Result<(), NewPivPinError> {
        // One value must be valid as both a PIN and a PUK on all supported firmware.
        if !(6..=8).contains(&value.len())
            || !value.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        {
            return Err(NewPivPinError::InvalidFormat);
        }
        if matches!(value, "123456" | "12345678") {
            return Err(NewPivPinError::FactoryDefault);
        }
        Ok(())
    }
}
