use crate::operation_context::OperationContext;
use crate::{NewPivPin, PivError};
use yubikit::{
    piv::{ManagementKey, PivPin, PivSession, TouchPolicy},
    smartcard::SmartCardConnection,
};
use zeroize::Zeroizing;

mod pivman_data;
mod pivman_storage;
use pivman_storage::PivmanStorage;
mod piv_credential_state;
use piv_credential_state::PivCredentialState;

/// Credential operations on the selected card's exclusive PIV session.
pub(super) struct PivCredentialManager<'a, C: SmartCardConnection> {
    session: &'a mut PivSession<C>,
}

impl<'a, C: SmartCardConnection> PivCredentialManager<'a, C> {
    pub(super) fn new(session: &'a mut PivSession<C>) -> Self {
        Self { session }
    }

    /// Called only during profile creation, with exclusive access to the selected card.
    pub(super) fn authorize_key_creation(
        &mut self,
        serial: u32,
        context: &mut OperationContext<'_>,
        check: impl Fn() -> Result<(), PivError>,
    ) -> Result<PivPin, PivError> {
        let state = PivCredentialState::read(self.session)?;
        if state.has_all_factory_defaults() {
            let pin = context.request_new_pin()?;
            check()?;
            self.ensure_unchanged(serial, &state)?;
            self.initialize(&state, &pin, check)?;
            Ok(pin.into_pin())
        } else {
            let pin = context.request_pin(state.has_any_factory_default())?;
            check()?;
            self.ensure_unchanged(serial, &state)?;
            self.session.verify_pin(&pin)?;
            let key = if state.uses_default_management_key() {
                state.factory_management_key()?
            } else {
                PivmanStorage::new(self.session).stored_management_key(state.management_key_type)?
            };
            self.session
                .authenticate(&key)
                .map_err(|_| PivError::Management)?;
            Ok(pin)
        }
    }

    fn ensure_unchanged(
        &mut self,
        serial: u32,
        expected: &PivCredentialState,
    ) -> Result<(), PivError> {
        if serial != self.session.get_serial()?
            || PivCredentialState::read(self.session)? != *expected
        {
            return Err(PivError::SettingsChanged);
        }
        Ok(())
    }

    fn initialize(
        &mut self,
        state: &PivCredentialState,
        pin: &NewPivPin,
        check: impl Fn() -> Result<(), PivError>,
    ) -> Result<(), PivError> {
        let pin = pin.as_pin();
        let session = &mut *self.session;
        let old_pin = PivPin::new("123456")?;
        let old_puk = PivPin::new("12345678")?;
        let factory = state.factory_management_key()?;
        let mut bytes = Zeroizing::new(vec![0; state.management_key_type.key_len()]);
        getrandom::fill(&mut bytes).map_err(PivError::backend)?;
        let new_key = ManagementKey::new(state.management_key_type, &bytes)?;
        let touch = match state.touch_policy {
            TouchPolicy::Always => true,
            TouchPolicy::Never | TouchPolicy::Default => false,
            _ => return Err(PivError::Storage),
        };
        session.verify_pin(&old_pin)?;
        session
            .authenticate(&factory)
            .map_err(|_| PivError::Management)?;
        let data = PivmanStorage::new(session).prepare(&bytes)?;
        // Defer cancellation until the shared settings are consistent. Never retry
        // a credential change after an ambiguous response.
        check()?;
        session
            .change_puk(&old_puk, pin)
            .map_err(|_| PivError::SetupInterrupted)?;
        session
            .change_pin(&old_pin, pin)
            .map_err(|_| PivError::SetupInterrupted)?;
        let mut protect = || -> Result<(), PivError> {
            session.verify_pin(pin)?;
            session.authenticate(&factory)?;
            PivmanStorage::new(session).store_key(&data, &bytes)?;
            session.set_management_key(&new_key, touch)?;
            session.authenticate(&new_key)?;
            PivmanStorage::new(session).publish(&data)?;
            let updated = PivCredentialState::read(session)?;
            if updated.has_any_factory_default() {
                return Err(PivError::SettingsChanged);
            }
            Ok(())
        };
        protect().map_err(|_| PivError::ProtectionInterrupted)
    }
}

#[cfg(test)]
mod tests;
