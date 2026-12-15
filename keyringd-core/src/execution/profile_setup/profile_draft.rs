use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

use crate::model::{ProfileId, device_key::LocalAuthentication, roaming_key::RoamingKey};

use super::RoamingKeyReadyProfileDraft;

#[derive(Clone)]
pub(super) struct ProfileDraft {
    id: ProfileId,
    display_name: String,
    device_key_local_authentication: LocalAuthentication,
    roaming_key_signature_algorithm: SshSignatureAlgorithm,
    device_key_signature_algorithm: SshSignatureAlgorithm,
}

impl ProfileDraft {
    pub(super) fn new(
        id: ProfileId,
        display_name: String,
        device_key_local_authentication: LocalAuthentication,
        roaming_key_signature_algorithm: SshSignatureAlgorithm,
        device_key_signature_algorithm: SshSignatureAlgorithm,
    ) -> Self {
        Self {
            id,
            display_name,
            device_key_local_authentication,
            roaming_key_signature_algorithm,
            device_key_signature_algorithm,
        }
    }

    pub(super) fn roaming_key_signature_algorithm(&self) -> SshSignatureAlgorithm {
        self.roaming_key_signature_algorithm.clone()
    }

    pub(super) fn with_roaming_key(self, roaming_key: RoamingKey) -> RoamingKeyReadyProfileDraft {
        RoamingKeyReadyProfileDraft::new(
            self.id,
            self.display_name,
            self.device_key_local_authentication,
            self.device_key_signature_algorithm,
            roaming_key,
        )
    }
}
