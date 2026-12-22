use crate::model::device_key::LocalAuthentication;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

/// Settings supplied once the Roaming Key is ready.
#[derive(Clone, Debug)]
pub struct DeviceKeySetupConfig {
    pub signature_algorithm: SshSignatureAlgorithm,
    pub local_authentication: LocalAuthentication,
}

impl Default for DeviceKeySetupConfig {
    fn default() -> Self {
        Self {
            signature_algorithm: SshSignatureAlgorithm::EcdsaSha2NistP256,
            local_authentication: LocalAuthentication::NotRequired,
        }
    }
}
