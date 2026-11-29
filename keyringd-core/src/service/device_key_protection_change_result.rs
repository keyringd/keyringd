use super::DeviceKeyMaterial;
use crate::model::device_key::DevicePrivateKeyHandle;

/// Whether changing Device Key protection preserved or replaced the key.
pub enum DeviceKeyProtectionChangeResult {
    /// The protection changed in place, so the public key must remain unchanged.
    ProtectionUpdated { updated_key: DeviceKeyMaterial },
    /// A new key resource replaced the previous key.
    KeyReplaced {
        new_key: DeviceKeyMaterial,
        previous_handle: DevicePrivateKeyHandle,
    },
}
