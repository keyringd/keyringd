use crate::{PivDeviceScanResult, PivError};

/// Discovers PIV devices without prompting for a PIN.
pub trait PivClient: Send + Sync {
    fn scan_devices(&self) -> Result<PivDeviceScanResult, PivError>;
}
