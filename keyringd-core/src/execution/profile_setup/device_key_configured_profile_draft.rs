use super::RoamingKeyReadyProfileDraft;
use crate::application::DeviceKeySetupConfig;
use crate::model::device_key::DeviceKeyAlgorithm;

pub(super) struct DeviceKeyConfiguredProfileDraft {
    pub(super) draft: RoamingKeyReadyProfileDraft,
    pub(super) config: DeviceKeySetupConfig,
    pub(super) algorithm: DeviceKeyAlgorithm,
}
