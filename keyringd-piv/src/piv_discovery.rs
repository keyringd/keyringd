use crate::{PivDeviceSession, PivWaitReason};
use yubikit::{
    core::{Transport, Version},
    management::{Capability, DeviceInfo, ManagementSession, UsbInterface},
    platform::{
        device::{list_devices, scan_usb_devices},
        pcsc::{PcscError, PcscSmartCardConnection, is_reader_usb, list_readers},
    },
};

/// Only a successful PIV probe may select the device for enrollment.
/// Management information is used for diagnostics, never as a substitute for that probe.
pub(super) fn creation_device() -> Result<u32, PivWaitReason> {
    let readers = match list_readers() {
        Ok(readers) => readers,
        Err(PcscError::Pcsc(pcsc::Error::NoService | pcsc::Error::ServiceStopped)) => vec![],
        Err(_) => return Err(PivWaitReason::Unavailable),
    };
    let mut usb = readers.iter().filter(|r| is_reader_usb(r));
    let Some(reader) = usb.next() else {
        return Err(hid_diagnosis());
    };
    if usb.next().is_some() {
        return Err(PivWaitReason::Multiple);
    }
    PivDeviceSession::open(reader)
        .and_then(|mut session| session.serial())
        .map_err(|_| {
            PcscSmartCardConnection::new(reader, true)
                .ok()
                .and_then(|c| ManagementSession::new(c).ok())
                .and_then(|mut session| session.read_device_info().ok())
                .map(|info| diagnose(&info))
                .unwrap_or(PivWaitReason::Unavailable)
        })
}

// Disabling PIV can remove the entire smart card interface.
fn hid_diagnosis() -> PivWaitReason {
    let Ok(devices) = list_devices(UsbInterface::OTP | UsbInterface::FIDO) else {
        return PivWaitReason::Unavailable;
    };
    match devices.as_slice() {
        [device] => diagnose(device.info()),
        [] => {
            // Windows can enumerate a HID device even when opening it is denied.
            unreadable_usb(scan_usb_devices().0.into_keys())
        }
        _ => PivWaitReason::Multiple,
    }
}

fn unreadable_usb(pids: impl Iterator<Item = u16>) -> PivWaitReason {
    let mut usb = pids.filter(|pid| *pid != 0); // Exclude NFC readers.
    match (usb.next(), usb.next()) {
        (None, _) => PivWaitReason::NotConnected,
        (_, Some(_)) => PivWaitReason::Multiple,
        // Yubico Security Key (FIDO only) and NEO (pre-5.3). A YubiKey
        // with only FIDO enabled can have PID 0x0402, which is ambiguous.
        (Some(0x0120 | 0x0110..=0x0116), _) => PivWaitReason::Unsupported,
        _ => PivWaitReason::Unavailable,
    }
}

fn diagnose(info: &DeviceInfo) -> PivWaitReason {
    classify(
        info.version,
        info.supported_capabilities.get(&Transport::Usb).copied(),
        info.config
            .enabled_capabilities
            .get(&Transport::Usb)
            .copied(),
    )
}

fn classify(
    version: Version,
    supported: Option<Capability>,
    enabled: Option<Capability>,
) -> PivWaitReason {
    if supported.is_some_and(|caps| !caps.contains(Capability::PIV))
        || (version >= Version(1, 0, 0) && version < Version(5, 3, 0))
    {
        PivWaitReason::Unsupported
    } else if supported.is_some_and(|caps| caps.contains(Capability::PIV))
        && enabled.is_some_and(|caps| !caps.contains(Capability::PIV))
    {
        PivWaitReason::Disabled
    } else {
        PivWaitReason::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inaccessible_fido_interface_does_not_imply_missing_or_disabled_piv() {
        assert_eq!(unreadable_usb([0].into_iter()), PivWaitReason::NotConnected);
        assert_eq!(
            unreadable_usb([0x0120].into_iter()),
            PivWaitReason::Unsupported
        );
        assert_eq!(
            unreadable_usb([0x0402].into_iter()),
            PivWaitReason::Unavailable
        );
    }

    #[test]
    fn distinguishes_disabled_unsupported_and_inaccessible_usb_piv() {
        let version = Version(5, 3, 0);
        let piv = Some(Capability::PIV);
        let other = Some(Capability(0));
        assert_eq!(classify(version, piv, other), PivWaitReason::Disabled);
        assert_eq!(classify(version, other, other), PivWaitReason::Unsupported);
        assert_eq!(
            classify(Version(5, 2, 9), piv, piv),
            PivWaitReason::Unsupported
        );
        for (version, supported, enabled) in [
            (version, piv, piv),
            (version, None, other),
            (version, piv, None),
            (Version(0, 0, 1), piv, piv),
        ] {
            assert_eq!(
                classify(version, supported, enabled),
                PivWaitReason::Unavailable
            );
        }
    }
}
