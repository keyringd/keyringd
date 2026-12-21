use crate::{PivError, PivPrompt};
use yubikit::{
    __internal::tlv::{tlv_append, tlv_encode},
    piv::{ManagementKey, ManagementKeyType, ObjectId, PivPin, PivSession, TouchPolicy},
    piv_util,
    smartcard::SmartCardConnection,
};
use zeroize::Zeroizing;

mod piv_credential_state;
use piv_credential_state::PivCredentialState;

/// Credential operations on the selected card's exclusive PIV session.
pub(super) struct PivCredentials<'a, C: SmartCardConnection> {
    session: &'a mut PivSession<C>,
}

impl<'a, C: SmartCardConnection> PivCredentials<'a, C> {
    pub(super) fn new(session: &'a mut PivSession<C>) -> Self {
        Self { session }
    }

    pub(super) fn authenticate_stored_management_key(&mut self) -> Result<(), PivError> {
        let key = self.stored_management_key(self.session.management_key_type())?;
        self.session
            .authenticate(&key)
            .map_err(|_| PivError::Management)?;
        Ok(())
    }

    /// Called only during profile creation, with exclusive access to the selected card.
    pub(super) fn authorize_key_creation(
        &mut self,
        serial: u32,
        prompt: impl Fn(PivPrompt) -> Result<Zeroizing<String>, PivError>,
        check: impl Fn() -> Result<(), PivError>,
    ) -> Result<PivPin, PivError> {
        let state = PivCredentialState::read(self.session)?;
        let request = state.prompt();
        let input = prompt(request)?;
        check()?;
        if serial != self.session.get_serial()? || PivCredentialState::read(self.session)? != state
        {
            return Err(PivError::SettingsChanged);
        }
        let pin = PivPin::new(&input)?;
        if request == PivPrompt::SetUp {
            PivPrompt::validate_new_pin(&input).map_err(PivError::backend)?;
            self.initialize(&state, &pin, check)?;
        } else {
            self.session.verify_pin(&pin)?;
            let key = if state.uses_default_management_key() {
                state.factory_management_key()?
            } else {
                self.stored_management_key(state.algorithm)?
            };
            self.session
                .authenticate(&key)
                .map_err(|_| PivError::Management)?;
        }
        Ok(pin)
    }

    fn stored_management_key(
        &mut self,
        algorithm: ManagementKeyType,
    ) -> Result<ManagementKey, PivError> {
        let entries = Zeroizing::new(piv_util::get_pivman_protected_data(self.session)?);
        entries
            .iter()
            .find(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
            .map(|(_, bytes)| ManagementKey::new(algorithm, bytes))
            .transpose()?
            .ok_or(PivError::PinProtectionRequired)
    }

    // Pivman object layout from yubikit::piv_util. Its combined setter activates the
    // random key before storing it. A disconnect there would lose the only copy.
    const ADMIN_DATA: u32 = 0x5fff00;
    const FLAGS: u32 = 0x81;
    const PROTECTED: u8 = 0x02;

    fn initialize(
        &mut self,
        state: &PivCredentialState,
        pin: &PivPin,
        check: impl Fn() -> Result<(), PivError>,
    ) -> Result<(), PivError> {
        let session = &mut *self.session;
        let old_pin = PivPin::new("123456")?;
        let old_puk = PivPin::new("12345678")?;
        let factory = state.factory_management_key()?;
        let mut bytes = Zeroizing::new(vec![0; state.algorithm.key_len()]);
        getrandom::fill(&mut bytes).map_err(PivError::backend)?;
        let new_key = ManagementKey::new(state.algorithm, &bytes)?;
        let touch = match state.touch {
            TouchPolicy::Always => true,
            TouchPolicy::Never | TouchPolicy::Default => false,
            _ => return Err(PivError::Storage),
        };
        session.verify_pin(&old_pin)?;
        session
            .authenticate(&factory)
            .map_err(|_| PivError::Management)?;
        let mut public = piv_util::get_pivman_data(session).map_err(|_| PivError::Storage)?;
        let protected = Zeroizing::new(
            piv_util::get_pivman_protected_data(session).map_err(|_| PivError::Storage)?,
        );
        if protected
            .iter()
            .any(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
        {
            return Err(PivError::Storage);
        }
        if let Some((_, flags)) = public.iter_mut().rfind(|(tag, _)| *tag == Self::FLAGS) {
            flags[0] |= Self::PROTECTED;
        } else {
            public.push((Self::FLAGS, vec![Self::PROTECTED]));
        }
        let mut admin = Vec::new();
        for (tag, value) in public {
            tlv_append(&mut admin, tag, &value);
        }
        let mut inner = Zeroizing::new(Vec::new());
        for (tag, value) in protected.iter() {
            tlv_append(&mut inner, *tag, value);
        }
        tlv_append(&mut inner, piv_util::TAG_PIVMAN_KEY, &bytes);
        let payload = Zeroizing::new(tlv_encode(0x88, &inner));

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
            session.put_object(ObjectId::Printed, Some(&payload))?;
            let saved = Zeroizing::new(piv_util::get_pivman_protected_data(session)?);
            if !saved
                .iter()
                .any(|(tag, value)| *tag == piv_util::TAG_PIVMAN_KEY && value == &*bytes)
            {
                return Err(PivError::Storage);
            }
            session.set_management_key(&new_key, touch)?;
            session.authenticate(&new_key)?;
            session.put_object_raw(Self::ADMIN_DATA, Some(&tlv_encode(0x80, &admin)))?;
            if !piv_util::has_stored_key(&piv_util::get_pivman_data(session)?) {
                return Err(PivError::Storage);
            }
            let updated = PivCredentialState::read(session)?;
            if updated.has_any_default_credential() {
                return Err(PivError::SettingsChanged);
            }
            Ok(())
        };
        protect().map_err(|_| PivError::ProtectionInterrupted)
    }
}

#[cfg(test)]
mod tests;
