use crate::PivError;
use yubikit::{
    piv::{DEFAULT_MANAGEMENT_KEY, ManagementKey, ManagementKeyType, PivSession, TouchPolicy},
    smartcard::SmartCardConnection,
};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct PivCredentialState {
    default_pin: bool,
    default_puk: bool,
    default_management_key: bool,
    pub(super) management_key_type: ManagementKeyType,
    pub(super) touch_policy: TouchPolicy,
}

impl PivCredentialState {
    pub(super) fn read(
        session: &mut PivSession<impl SmartCardConnection>,
    ) -> Result<Self, PivError> {
        let pin = session.get_pin_metadata()?;
        let puk = session.get_puk_metadata()?;
        let management = session.get_management_key_metadata()?;
        if pin.attempts_remaining == 0 {
            return Err(PivError::PinBlocked);
        }
        let state = Self {
            default_pin: pin.default_value,
            default_puk: puk.default_value,
            default_management_key: management.default_value,
            management_key_type: management.key_type,
            touch_policy: management.touch_policy,
        };
        // A blocked PUK can be intentional on an already configured key.
        if state.has_all_factory_defaults() && puk.attempts_remaining == 0 {
            return Err(PivError::PukBlocked);
        }
        Ok(state)
    }

    pub(super) fn has_all_factory_defaults(&self) -> bool {
        self.default_pin && self.default_puk && self.default_management_key
    }

    pub(super) fn factory_management_key(&self) -> Result<ManagementKey, PivError> {
        Ok(ManagementKey::new(
            self.management_key_type,
            DEFAULT_MANAGEMENT_KEY,
        )?)
    }

    pub(super) fn has_any_factory_default(&self) -> bool {
        self.default_pin || self.default_puk || self.default_management_key
    }

    pub(super) fn uses_default_management_key(&self) -> bool {
        self.default_management_key
    }
}
