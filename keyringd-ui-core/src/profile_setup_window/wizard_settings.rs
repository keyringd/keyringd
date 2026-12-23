use super::{SignatureSettings, UsbKeyMethod, WizardPage};
use keyringd_core::{application::RoamingKeyLocation, model::roaming_key::PivKeyAlgorithm};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WizardSettings {
    pub(super) page: WizardPage,
    pub(super) intent_selected: bool,
    pub(super) location: RoamingKeyLocation,
    pub(super) signature_draft: Option<SignatureSettings>,
    pub(super) usb_method: UsbKeyMethod,
    pub(super) piv_algorithm: PivKeyAlgorithm,
    pub(super) passkey_signature_algorithm: SshSignatureAlgorithm,
    pub(super) local_auth: bool,
}

impl Default for WizardSettings {
    fn default() -> Self {
        Self {
            page: WizardPage::default(),
            intent_selected: false,
            location: RoamingKeyLocation::default(),
            signature_draft: None,
            usb_method: UsbKeyMethod::default(),
            piv_algorithm: PivKeyAlgorithm::default(),
            passkey_signature_algorithm: SshSignatureAlgorithm::SkEcdsaSha2NistP256,
            local_auth: false,
        }
    }
}
