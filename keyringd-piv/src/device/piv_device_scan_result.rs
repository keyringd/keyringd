use super::PivDevice;

/// Available USB YubiKeys and counts of other detected keys by reason.
#[derive(Default)]
pub struct PivDeviceScanResult {
    pub devices: Vec<PivDevice>,
    /// USB PIV is supported but disabled.
    pub disabled: usize,
    /// The device or firmware does not support the required PIV operations.
    pub unsupported: usize,
    /// PIV could not be accessed or its status could not be determined.
    pub unavailable: usize,
}

impl PivDeviceScanResult {
    /// Total number of detected keys, including those that cannot be used.
    pub fn device_count(&self) -> usize {
        self.devices.len() + self.disabled + self.unsupported + self.unavailable
    }
}
