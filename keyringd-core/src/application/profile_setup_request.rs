use super::{PasskeyTransport, RoamingKeyChoice, RoamingKeyMethod};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

pub struct ProfileSetupRequest {
    pub display_name: String,
    pub roaming_key: RoamingKeyChoice,
    pub method: RoamingKeyMethod,
}

impl ProfileSetupRequest {
    pub fn new(display_name: String, roaming_key: RoamingKeyChoice) -> Self {
        Self {
            display_name,
            roaming_key,
            method: RoamingKeyMethod::Passkey {
                transport: PasskeyTransport::Automatic,
                signature_algorithm: SshSignatureAlgorithm::SkEcdsaSha2NistP256,
            },
        }
    }
}
