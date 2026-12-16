use super::WizardPage;
use keyringd_core::application::PasskeyTransport;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WizardSettings {
    pub(super) page: WizardPage,
    pub(super) intent_selected: bool,
    pub(super) transport: PasskeyTransport,
    pub(super) ca_p384: bool,
    pub(super) ca_expanded: bool,
    pub(super) local_auth: bool,
}
