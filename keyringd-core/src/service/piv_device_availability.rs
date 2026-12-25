use crate::application::PivWaitReason;

/// Result of checking whether exactly one device is ready for PIV operations.
pub enum PivDeviceAvailability {
    Ready { serial: u32 },
    Waiting(PivWaitReason),
}
