use crate::model::{Profile, ProfileId, device_key::DeviceKey, roaming_key::RoamingKey};

pub(super) struct DeviceKeyReadyProfileDraft {
    id: ProfileId,
    display_name: String,
    roaming_key: RoamingKey,
    device_key: DeviceKey,
}

impl DeviceKeyReadyProfileDraft {
    pub(super) fn new(
        id: ProfileId,
        display_name: String,
        roaming_key: RoamingKey,
        device_key: DeviceKey,
    ) -> Self {
        Self {
            id,
            display_name,
            roaming_key,
            device_key,
        }
    }

    pub(super) fn complete(self) -> Result<Profile, &'static str> {
        Profile::new(
            self.id,
            self.display_name,
            true,
            self.device_key,
            self.roaming_key,
        )
    }
}
