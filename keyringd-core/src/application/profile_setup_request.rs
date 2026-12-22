use super::{RoamingKeyChoice, RoamingKeyLocation, RoamingKeySetup};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

pub struct ProfileSetupRequest {
    pub display_name: String,
    pub roaming_key: RoamingKeySetup,
}

impl ProfileSetupRequest {
    pub fn new(display_name: String, roaming_key: RoamingKeyChoice) -> Self {
        Self {
            display_name,
            roaming_key: RoamingKeySetup::passkey(
                roaming_key,
                RoamingKeyLocation::default(),
                SshSignatureAlgorithm::SkEcdsaSha2NistP256,
            ),
        }
    }
}
