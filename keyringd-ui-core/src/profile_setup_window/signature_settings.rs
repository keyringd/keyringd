use super::{SignatureChoice, WizardSettings};
use crate::text;
use keyringd_core::model::roaming_key::PivKeyAlgorithm;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm as Algorithm;

/// Uncommitted choice while the signature settings window is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignatureSettings {
    Passkey(Algorithm),
    Piv(PivKeyAlgorithm),
    Device(Algorithm),
}

static PASSKEY_CHOICES: &[SignatureChoice] = &[
    SignatureChoice {
        value: SignatureSettings::Passkey(Algorithm::SkEcdsaSha2NistP256),
        label: text::SETUP_CA_DEFAULT,
        description: text::SETUP_CA_DEFAULT_HELP,
        identifier: "profile-setup.ca-p256",
    },
    SignatureChoice {
        value: SignatureSettings::Passkey(Algorithm::SkEcdsaSha2NistP384),
        label: text::SETUP_CA_P384,
        description: text::SETUP_CA_P384_HELP,
        identifier: "profile-setup.ca-p384",
    },
];

static PIV_CHOICES: &[SignatureChoice] = &[
    SignatureChoice {
        value: SignatureSettings::Piv(PivKeyAlgorithm::EccP256),
        label: "PIV · P-256",
        description: "ecdsa-sha2-nistp256 · Check that your SSH servers accept P-256 CA signatures.",
        identifier: "profile-setup.ca-p256",
    },
    SignatureChoice {
        value: SignatureSettings::Piv(PivKeyAlgorithm::EccP384),
        label: "PIV · P-384",
        description: "ecdsa-sha2-nistp384 · Requires P-384 support on your YubiKey and SSH servers.",
        identifier: "profile-setup.ca-p384",
    },
];

static DEVICE_CHOICES: &[SignatureChoice] = &[
    SignatureChoice {
        value: SignatureSettings::Device(Algorithm::EcdsaSha2NistP256),
        label: text::PROFILE_SETUP_ECDSA_FORMAT,
        description: text::PROFILE_SETUP_ECDSA_DESCRIPTION,
        identifier: "profile-setup.ecdsa-format",
    },
    SignatureChoice {
        value: SignatureSettings::Device(Algorithm::EcdsaSha2NistP384),
        label: text::PROFILE_SETUP_ECDSA_P384_FORMAT,
        description: text::PROFILE_SETUP_ECDSA_P384_DESCRIPTION,
        identifier: "profile-setup.ecdsa-p384-format",
    },
    SignatureChoice {
        value: SignatureSettings::Device(Algorithm::SkEcdsaSha2NistP256),
        label: text::PROFILE_SETUP_SECURITY_KEY_FORMAT,
        description: text::PROFILE_SETUP_SECURITY_KEY_DESCRIPTION,
        identifier: "profile-setup.sk-format",
    },
];

impl SignatureSettings {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Passkey(_) | Self::Piv(_) => text::SETUP_CA,
            Self::Device(_) => text::PROFILE_SETUP_SIGNATURE_FORMAT,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::Passkey(_) | Self::Piv(_) => "",
            Self::Device(_) => text::PROFILE_SETUP_SIGNATURE_DESCRIPTION,
        }
    }

    pub fn choices(&self) -> &'static [SignatureChoice] {
        match self {
            Self::Passkey(_) => PASSKEY_CHOICES,
            Self::Piv(_) => PIV_CHOICES,
            Self::Device(_) => DEVICE_CHOICES,
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.choices()
            .iter()
            .position(|choice| choice.value == *self)
    }

    pub(super) fn select(&mut self, index: usize) {
        if let Some(choice) = self.choices().get(index) {
            *self = choice.value.clone();
        }
    }

    pub(super) fn apply(self, wizard: &mut WizardSettings, device_algorithm: &mut Algorithm) {
        match self {
            Self::Passkey(value) => wizard.passkey_signature_algorithm = value,
            Self::Piv(value) => wizard.piv_algorithm = value,
            Self::Device(value) => *device_algorithm = value,
        }
    }
}
