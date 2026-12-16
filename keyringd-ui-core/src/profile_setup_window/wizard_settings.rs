use super::{SignatureSettings, WizardPage};
use keyringd_core::application::RoamingKeyLocation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WizardSettings {
    pub(super) page: WizardPage,
    pub(super) intent_selected: bool,
    pub(super) location: RoamingKeyLocation,
    pub(super) signature_draft: Option<SignatureSettings>,
    pub(super) ca_p384: bool,
    pub(super) local_auth: bool,
}
