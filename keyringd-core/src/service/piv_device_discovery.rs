use crate::application::PivWaitReason;

/// Result of checking whether exactly one device is ready for PIV key creation.
pub enum PivDeviceDiscovery {
    Ready { serial: u32 },
    Waiting(PivWaitReason),
}
