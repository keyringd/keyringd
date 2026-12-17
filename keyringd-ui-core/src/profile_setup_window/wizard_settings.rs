use super::{SignatureSettings, WizardPage};
use keyringd_core::application::PasskeyTransport;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WizardSettings {
    pub(super) page: WizardPage,
    pub(super) intent_selected: bool,
    pub(super) transport: PasskeyTransport,
    pub(super) signature_draft: Option<SignatureSettings>,
    pub(super) piv: bool,
    pub(super) piv_p384: bool,
    pub(super) ca_p384: bool,
    pub(super) local_auth: bool,
}
