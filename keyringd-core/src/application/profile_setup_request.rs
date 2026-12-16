use super::RoamingKeyChoice;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

pub struct ProfileSetupRequest {
    pub display_name: String,
    pub roaming_key: RoamingKeyChoice,
    pub roaming_key_signature_algorithm: SshSignatureAlgorithm,
}

impl ProfileSetupRequest {
    pub fn new(display_name: String, roaming_key: RoamingKeyChoice) -> Self {
        Self {
            display_name,
            roaming_key,
            roaming_key_signature_algorithm: SshSignatureAlgorithm::SkEcdsaSha2NistP256,
        }
    }
}
