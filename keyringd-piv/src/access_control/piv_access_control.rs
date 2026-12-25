use super::{
    management_key_update::ManagementKeyUpdate, piv_access_settings::PivAccessSettings,
    pivman_storage::PivmanStorage,
};
use crate::PivError;
use tokio_util::sync::CancellationToken;
use yubikit::{
    piv::{
        DEFAULT_MANAGEMENT_KEY, ManagementKey, ManagementKeyType, PivPin, PivSession, TouchPolicy,
    },
    smartcard::SmartCardConnection,
};

/// Applies PIV access settings and authenticates key creation using a supplied PIN.
pub(crate) struct PivAccessControl<'a, C: SmartCardConnection> {
    session: &'a mut PivSession<C>,
}

impl<'a, C: SmartCardConnection> PivAccessControl<'a, C> {
    pub(crate) fn new(session: &'a mut PivSession<C>) -> Self {
        Self { session }
    }

    pub(crate) fn set_up_access_control(
        &mut self,
        serial: u32,
        settings: &PivAccessSettings,
        pin: &PivPin,
        cancellation: &CancellationToken,
    ) -> Result<(), PivError> {
        if !settings.has_all_factory_defaults() {
            return Err(PivError::SettingsChanged);
        }
        self.verify_device_and_settings(serial, settings)?;
        self.apply_access_control_settings(settings, pin, cancellation)
    }

    pub(crate) fn authenticate_for_key_creation(
        &mut self,
        serial: u32,
        settings: &PivAccessSettings,
        pin: &PivPin,
    ) -> Result<(), PivError> {
        if settings.has_all_factory_defaults() {
            return Err(PivError::SettingsChanged);
        }
        self.verify_device_and_settings(serial, settings)?;
        self.session.verify_pin(pin)?;
        let key = if settings.uses_default_management_key() {
            Self::factory_management_key(settings.management_key_type)?
        } else {
            PivmanStorage::new(self.session).read_management_key(settings.management_key_type)?
        };
        self.session
            .authenticate(&key)
            .map_err(|source| PivError::Management(source.into()))
    }

    fn verify_device_and_settings(
        &mut self,
        serial: u32,
        expected: &PivAccessSettings,
    ) -> Result<(), PivError> {
        if serial != self.session.get_serial()?
            || PivAccessSettings::read(self.session)? != *expected
        {
            return Err(PivError::SettingsChanged);
        }
        Ok(())
    }

    fn apply_access_control_settings(
        &mut self,
        settings: &PivAccessSettings,
        pin: &PivPin,
        cancellation: &CancellationToken,
    ) -> Result<(), PivError> {
        let old_pin = PivPin::new("123456")?;
        let old_puk = PivPin::new("12345678")?;
        let factory = Self::factory_management_key(settings.management_key_type)?;
        let touch = match settings.touch_policy {
            TouchPolicy::Always => true,
            TouchPolicy::Never | TouchPolicy::Default => false,
            _ => {
                return Err(PivError::Storage(
                    "unsupported management key touch policy".into(),
                ));
            }
        };
        self.session.verify_pin(&old_pin)?;
        self.session
            .authenticate(&factory)
            .map_err(|source| PivError::Management(source.into()))?;
        let update = PivmanStorage::new(self.session)
            .prepare_management_key_update(settings.management_key_type)?;
        // Defer cancellation until the shared settings are consistent. Never retry
        // a credential change after an ambiguous response.
        if cancellation.is_cancelled() {
            return Err(PivError::Cancelled);
        }
        self.session
            .change_puk(&old_puk, pin)
            .map_err(|source| PivError::SetupInterrupted(source.into()))?;
        self.session
            .change_pin(&old_pin, pin)
            .map_err(|source| PivError::SetupInterrupted(source.into()))?;
        self.protect_management_key_with_pin(pin, &factory, touch, &update)
            .map_err(|source| PivError::ProtectionInterrupted(source.into()))
    }

    fn factory_management_key(key_type: ManagementKeyType) -> Result<ManagementKey, PivError> {
        Ok(ManagementKey::new(key_type, DEFAULT_MANAGEMENT_KEY)?)
    }

    fn protect_management_key_with_pin(
        &mut self,
        pin: &PivPin,
        factory: &ManagementKey,
        touch: bool,
        update: &ManagementKeyUpdate,
    ) -> Result<(), PivError> {
        self.session.verify_pin(pin)?;
        self.session.authenticate(factory)?;
        PivmanStorage::new(self.session).write_management_key(update)?;
        self.session
            .set_management_key(&update.management_key, touch)?;
        self.session.authenticate(&update.management_key)?;
        PivmanStorage::new(self.session).write_management_key_metadata(update)?;
        let updated = PivAccessSettings::read(self.session)?;
        if updated.has_any_factory_default() {
            return Err(PivError::SettingsChanged);
        }
        Ok(())
    }
}
