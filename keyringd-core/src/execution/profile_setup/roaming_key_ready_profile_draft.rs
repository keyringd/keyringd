use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

use crate::model::{
    ProfileId,
    device_key::{DeviceKey, LocalAuthentication},
    roaming_key::RoamingKey,
};

use super::DeviceKeyReadyProfileDraft;

#[derive(Clone)]
pub(super) struct RoamingKeyReadyProfileDraft {
    id: ProfileId,
    display_name: String,
    device_key_local_authentication: LocalAuthentication,
    device_key_signature_algorithm: SshSignatureAlgorithm,
    roaming_key: RoamingKey,
}

impl RoamingKeyReadyProfileDraft {
    pub(super) fn new(
        id: ProfileId,
        display_name: String,
        device_key_local_authentication: LocalAuthentication,
        device_key_signature_algorithm: SshSignatureAlgorithm,
        roaming_key: RoamingKey,
    ) -> Self {
        Self {
            id,
            display_name,
            device_key_local_authentication,
            device_key_signature_algorithm,
            roaming_key,
        }
    }

    pub(super) fn display_name(&self) -> &str {
        &self.display_name
    }
    pub(super) fn device_key_local_authentication(&self) -> LocalAuthentication {
        self.device_key_local_authentication
    }
    pub(super) fn device_key_signature_algorithm(&self) -> SshSignatureAlgorithm {
        self.device_key_signature_algorithm.clone()
    }

    pub(super) fn roaming_key(&self) -> &RoamingKey {
        &self.roaming_key
    }

    pub(super) fn with_device_key(self, device_key: DeviceKey) -> DeviceKeyReadyProfileDraft {
        DeviceKeyReadyProfileDraft::new(self.id, self.display_name, self.roaming_key, device_key)
    }
}
