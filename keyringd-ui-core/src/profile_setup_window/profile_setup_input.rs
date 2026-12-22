use keyringd_core::application::RoamingKeyChoice;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

/// Values collected up front by the current setup form.
pub struct ProfileSetupInput {
    pub display_name: String,
    pub roaming_key: RoamingKeyChoice,
    pub device_key_signature_algorithm: SshSignatureAlgorithm,
}
