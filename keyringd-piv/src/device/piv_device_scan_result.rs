use super::PivDevice;
use yubikit::{
    core::{Transport, Version},
    management::{Capability, DeviceInfo},
};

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

    pub(crate) fn record_device_info(&mut self, info: &DeviceInfo) {
        self.record_piv_support(
            info.version,
            info.supported_capabilities.get(&Transport::Usb).copied(),
            info.config
                .enabled_capabilities
                .get(&Transport::Usb)
                .copied(),
        );
    }

    pub(crate) fn record_usb_pid(&mut self, pid: u16) {
        match pid {
            // FIDO-only Security Key or NEO (pre-5.3).
            0x0120 | 0x0110..=0x0116 => self.unsupported += 1,
            // A YubiKey with only FIDO enabled can have PID 0x0402.
            _ => self.unavailable += 1,
        }
    }

    fn record_piv_support(
        &mut self,
        version: Version,
        supported: Option<Capability>,
        enabled: Option<Capability>,
    ) {
        if supported.is_some_and(|caps| !caps.contains(Capability::PIV))
            || (version >= Version(1, 0, 0) && version < Version(5, 3, 0))
        {
            self.unsupported += 1;
        } else if supported.is_some_and(|caps| caps.contains(Capability::PIV))
            && enabled.is_some_and(|caps| !caps.contains(Capability::PIV))
        {
            self.disabled += 1;
        } else {
            self.unavailable += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inaccessible_fido_interface_does_not_imply_missing_or_disabled_piv() {
        let mut result = PivDeviceScanResult::default();
        result.record_usb_pid(0x0120);
        assert_eq!(result.unsupported, 1);
        result.record_usb_pid(0x0402);
        assert_eq!(result.unavailable, 1);
    }

    #[test]
    fn distinguishes_disabled_unsupported_and_inaccessible_usb_piv() {
        let version = Version(5, 3, 0);
        let piv = Some(Capability::PIV);
        let other = Some(Capability(0));
        let mut result = PivDeviceScanResult::default();
        result.record_piv_support(version, piv, other);
        assert_eq!(result.disabled, 1);
        result.record_piv_support(version, other, other);
        result.record_piv_support(Version(5, 2, 9), piv, piv);
        assert_eq!(result.unsupported, 2);
        for (version, supported, enabled) in [
            (version, piv, piv),
            (version, None, other),
            (version, piv, None),
            (Version(0, 0, 1), piv, piv),
        ] {
            result.record_piv_support(version, supported, enabled);
        }
        assert_eq!(result.unavailable, 4);
        assert_eq!(result.device_count(), 7);
    }
}
