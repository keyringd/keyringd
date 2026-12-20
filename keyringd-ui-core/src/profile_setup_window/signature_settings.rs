use super::{ProfileSetupScreen, ProfileSetupWindowState, WizardSettings};
use crate::text;
use keyringd_core::model::roaming_key::PivKeyAlgorithm;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm as Algorithm;

/// Uncommitted choice while the signature settings window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureSettings {
    Ca {
        method: super::UsbKeyMethod,
        selected: usize,
    },
    Device {
        selected: usize,
    },
}

impl SignatureSettings {
    pub(super) fn for_page(state: &ProfileSetupWindowState) -> Option<Self> {
        if state.screen() != ProfileSetupScreen::Form {
            return None;
        }
        if state.show_ca()
            && matches!(
                state.page(),
                super::WizardPage::UsbMethod | super::WizardPage::PhonePreparation
            )
        {
            Some(Self::Ca {
                method: state.usb_method(),
                selected: usize::from(state.ca_p384()),
            })
        } else if state.configuring_device() {
            Some(Self::Device {
                selected: match state.signature_algorithm() {
                    Algorithm::EcdsaSha2NistP384 => 1,
                    Algorithm::SkEcdsaSha2NistP256 => 2,
                    _ => 0,
                },
            })
        } else {
            None
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Ca { .. } => text::SETUP_CA,
            Self::Device { .. } => text::PROFILE_SETUP_SIGNATURE_FORMAT,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Ca { .. } => "",
            Self::Device { .. } => text::PROFILE_SETUP_SIGNATURE_DESCRIPTION,
        }
    }

    pub fn choices(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Ca {
                method: super::UsbKeyMethod::Piv,
                ..
            } => &[
                (
                    "PIV · P-256",
                    "ecdsa-sha2-nistp256 · Check that your SSH servers accept P-256 CA signatures.",
                ),
                (
                    "PIV · P-384",
                    "ecdsa-sha2-nistp384 · Requires P-384 support on your YubiKey and SSH servers.",
                ),
            ],
            Self::Ca { .. } => &[
                (text::SETUP_CA_DEFAULT, text::SETUP_CA_DEFAULT_HELP),
                (text::SETUP_CA_P384, text::SETUP_CA_P384_HELP),
            ],
            Self::Device { .. } => &[
                (
                    text::PROFILE_SETUP_ECDSA_FORMAT,
                    text::PROFILE_SETUP_ECDSA_DESCRIPTION,
                ),
                (
                    text::PROFILE_SETUP_ECDSA_P384_FORMAT,
                    text::PROFILE_SETUP_ECDSA_P384_DESCRIPTION,
                ),
                (
                    text::PROFILE_SETUP_SECURITY_KEY_FORMAT,
                    text::PROFILE_SETUP_SECURITY_KEY_DESCRIPTION,
                ),
            ],
        }
    }

    pub fn selected(self) -> usize {
        match self {
            Self::Ca { selected, .. } | Self::Device { selected } => selected,
        }
    }

    pub(super) fn select(&mut self, index: usize) {
        if index >= self.choices().len() {
            return;
        }
        match self {
            Self::Ca { selected, .. } | Self::Device { selected } => *selected = index,
        }
    }

    pub(super) fn apply(self, wizard: &mut WizardSettings, algorithm: &mut Algorithm) {
        match self {
            Self::Ca {
                method: super::UsbKeyMethod::Piv,
                selected,
            } => {
                wizard.piv_algorithm = match selected {
                    0 => PivKeyAlgorithm::EccP256,
                    1 => PivKeyAlgorithm::EccP384,
                    _ => unreachable!("invalid PIV signature choice"),
                }
            }
            Self::Ca { selected, .. } => {
                wizard.passkey_signature_algorithm = match selected {
                    0 => Algorithm::SkEcdsaSha2NistP256,
                    1 => Algorithm::SkEcdsaSha2NistP384,
                    _ => unreachable!("invalid Passkey format"),
                }
            }
            Self::Device { selected } => {
                *algorithm = match selected {
                    0 => Algorithm::EcdsaSha2NistP256,
                    1 => Algorithm::EcdsaSha2NistP384,
                    2 => Algorithm::SkEcdsaSha2NistP256,
                    _ => unreachable!("invalid device signature choice"),
                }
            }
        }
    }
}
