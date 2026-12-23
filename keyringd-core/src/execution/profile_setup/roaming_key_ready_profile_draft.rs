use super::DeviceKeyConfiguredProfileDraft;
use crate::application::{DeviceKeySetupConfig, OperationRejectionReason};

use crate::model::{ProfileId, device_key::DeviceKey, roaming_key::RoamingKey};

use super::DeviceKeyReadyProfileDraft;

#[derive(Clone)]
pub(super) struct RoamingKeyReadyProfileDraft {
    id: ProfileId,
    display_name: String,
    roaming_key: RoamingKey,
}

impl RoamingKeyReadyProfileDraft {
    pub(super) fn new(id: ProfileId, display_name: String, roaming_key: RoamingKey) -> Self {
        Self {
            id,
            display_name,
            roaming_key,
        }
    }

    pub(super) fn with_device_key_config(
        self,
        config: DeviceKeySetupConfig,
    ) -> Result<DeviceKeyConfiguredProfileDraft, OperationRejectionReason> {
        let algorithm =
            DeviceKey::algorithm_for_signature_algorithm(&config.signature_algorithm)
                .map_err(|_| OperationRejectionReason::UnsupportedDeviceKeySignatureAlgorithm)?;
        Ok(DeviceKeyConfiguredProfileDraft {
            draft: self,
            config,
            algorithm,
        })
    }

    pub(super) fn display_name(&self) -> &str {
        &self.display_name
    }

    pub(super) fn roaming_key(&self) -> &RoamingKey {
        &self.roaming_key
    }

    pub(super) fn with_device_key(self, device_key: DeviceKey) -> DeviceKeyReadyProfileDraft {
        DeviceKeyReadyProfileDraft::new(self.id, self.display_name, self.roaming_key, device_key)
    }
}
