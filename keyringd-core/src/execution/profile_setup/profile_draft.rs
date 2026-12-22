use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

use crate::model::{ProfileId, roaming_key::RoamingKey};

use super::RoamingKeyReadyProfileDraft;

#[derive(Clone)]
pub(super) struct ProfileDraft {
    id: ProfileId,
    display_name: String,
    roaming_key_signature_algorithm: SshSignatureAlgorithm,
}

impl ProfileDraft {
    pub(super) fn new(
        id: ProfileId,
        display_name: String,
        roaming_key_signature_algorithm: SshSignatureAlgorithm,
    ) -> Self {
        Self {
            id,
            display_name,
            roaming_key_signature_algorithm,
        }
    }

    pub(super) fn roaming_key_signature_algorithm(&self) -> SshSignatureAlgorithm {
        self.roaming_key_signature_algorithm.clone()
    }

    pub(super) fn with_roaming_key(self, roaming_key: RoamingKey) -> RoamingKeyReadyProfileDraft {
        RoamingKeyReadyProfileDraft::new(self.id, self.display_name, roaming_key)
    }
}
