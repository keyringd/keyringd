use super::{RoamingKeyChoice, RoamingKeyLocation};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

pub struct ProfileSetupRequest {
    pub display_name: String,
    pub roaming_key: RoamingKeyChoice,
    pub location: Option<RoamingKeyLocation>,
    pub device_key_signature_algorithm: SshSignatureAlgorithm,
    /// Creation format. Recovery retains the SK/WebAuthn preference and detects the curve.
    pub roaming_key_signature_algorithm: SshSignatureAlgorithm,
}

impl ProfileSetupRequest {
    pub fn new(display_name: String, roaming_key: RoamingKeyChoice) -> Self {
        Self {
            display_name,
            roaming_key,
            location: Some(RoamingKeyLocation::default()),
            device_key_signature_algorithm: SshSignatureAlgorithm::EcdsaSha2NistP256,
            roaming_key_signature_algorithm: SshSignatureAlgorithm::SkEcdsaSha2NistP256,
        }
    }
}
