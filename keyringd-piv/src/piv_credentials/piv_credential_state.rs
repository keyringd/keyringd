use crate::{PivError, PivPrompt};
use yubikit::{
    piv::{DEFAULT_MANAGEMENT_KEY, ManagementKey, ManagementKeyType, PivSession, TouchPolicy},
    smartcard::SmartCardConnection,
};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct PivCredentialState {
    default_pin: bool,
    default_puk: bool,
    default_management: bool,
    pub(super) algorithm: ManagementKeyType,
    pub(super) touch: TouchPolicy,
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
            default_management: management.default_value,
            algorithm: management.key_type,
            touch: management.touch_policy,
        };
        // A blocked PUK can be intentional on an already configured key.
        if state.prompt() == PivPrompt::SetUp && puk.attempts_remaining == 0 {
            return Err(PivError::PukBlocked);
        }
        Ok(state)
    }

    pub(super) fn prompt(&self) -> PivPrompt {
        if self.default_pin && self.default_puk && self.default_management {
            PivPrompt::SetUp
        } else {
            PivPrompt::Pin {
                default_pin: self.default_pin,
                default_puk: self.default_puk,
                default_management: self.default_management,
            }
        }
    }

    pub(super) fn factory_management_key(&self) -> Result<ManagementKey, PivError> {
        Ok(ManagementKey::new(self.algorithm, DEFAULT_MANAGEMENT_KEY)?)
    }

    pub(super) fn has_any_default_credential(&self) -> bool {
        self.default_pin || self.default_puk || self.default_management
    }

    pub(super) fn uses_default_management_key(&self) -> bool {
        self.default_management
    }
}
