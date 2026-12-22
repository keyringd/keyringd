use super::{RoamingKeyChoice, RoamingKeyLocation};
use crate::model::roaming_key::PivKeyAlgorithm;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

/// A PIV key is never created by falling back from a failed Passkey operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoamingKeySetup {
    CreatePasskey {
        location: RoamingKeyLocation,
        signature_algorithm: SshSignatureAlgorithm,
    },
    RecoverPasskey {
        location: RoamingKeyLocation,
        signature_algorithm: SshSignatureAlgorithm,
    },
    CreatePiv {
        algorithm: PivKeyAlgorithm,
    },
    RecoverPiv,
}

impl RoamingKeySetup {
    pub fn passkey(
        choice: RoamingKeyChoice,
        location: RoamingKeyLocation,
        signature_algorithm: SshSignatureAlgorithm,
    ) -> Self {
        match choice {
            RoamingKeyChoice::CreateNew => Self::CreatePasskey {
                location,
                signature_algorithm,
            },
            RoamingKeyChoice::Existing => Self::RecoverPasskey {
                location,
                signature_algorithm,
            },
        }
    }

    pub fn choice(&self) -> RoamingKeyChoice {
        match self {
            Self::CreatePasskey { .. } | Self::CreatePiv { .. } => RoamingKeyChoice::CreateNew,
            Self::RecoverPasskey { .. } | Self::RecoverPiv => RoamingKeyChoice::Existing,
        }
    }
}
