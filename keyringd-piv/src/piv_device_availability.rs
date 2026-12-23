use crate::PivWaitReason;

/// Result of checking whether exactly one device is ready for PIV key creation.
pub enum PivDeviceAvailability {
    Ready { serial: u32 },
    Waiting(PivWaitReason),
}
