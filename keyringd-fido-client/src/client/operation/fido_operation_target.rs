use keyringd_fido::{AuthenticatorTransport, webauthn::PublicKeyCredentialHint};

use crate::{FidoClientError, usb::UsbHidDeviceHandle};

/// Selects one authenticator route for a FIDO operation.
///
/// A USB target may be narrowed to one backend-defined device handle. Hybrid
/// retains the route rather than a connection to a particular phone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FidoOperationTarget {
    Unselected,
    Usb {
        device_handle: Option<UsbHidDeviceHandle>,
    },
    Hybrid,
    Internal,
}

impl FidoOperationTarget {
    pub(crate) fn from_hints(hints: &[PublicKeyCredentialHint]) -> Self {
        let usb = hints.iter().any(|hint| hint.as_str() == "security-key");
        let hybrid = hints.iter().any(|hint| hint.as_str() == "hybrid");
        let internal = hints.iter().any(|hint| hint.as_str() == "client-device");
        match (usb, hybrid, internal) {
            (true, false, false) => Self::Usb {
                device_handle: None,
            },
            (false, true, false) => Self::Hybrid,
            (false, false, true) => Self::Internal,
            _ => Self::Unselected,
        }
    }

    pub(crate) fn with_usb_device_handle(
        self,
        device_handle: Option<UsbHidDeviceHandle>,
    ) -> Result<Self, FidoClientError> {
        let Some(device_handle) = device_handle else {
            return Ok(self);
        };
        match self {
            Self::Unselected | Self::Usb { .. } => Ok(Self::Usb {
                device_handle: Some(device_handle),
            }),
            Self::Hybrid | Self::Internal => Err(FidoClientError::UnsupportedRequirement(
                "a USB device handle conflicts with the selected authenticator route".into(),
            )),
        }
    }

    pub fn hints(&self) -> Vec<PublicKeyCredentialHint> {
        match self {
            Self::Unselected => Vec::new(),
            Self::Usb { .. } => vec![PublicKeyCredentialHint::security_key()],
            Self::Hybrid => vec![PublicKeyCredentialHint::hybrid()],
            Self::Internal => vec![PublicKeyCredentialHint::client_device()],
        }
    }

    pub fn usb_device_handle(&self) -> Option<&UsbHidDeviceHandle> {
        match self {
            Self::Usb { device_handle } => device_handle.as_ref(),
            Self::Unselected | Self::Hybrid | Self::Internal => None,
        }
    }

    /// Retains the first successful route and rejects later route or device changes.
    pub fn remember(
        &mut self,
        transport: &AuthenticatorTransport,
        usb_device_handle: Option<&UsbHidDeviceHandle>,
    ) -> Result<(), FidoOperationTargetError> {
        let selected = Self::from_result(transport, usb_device_handle)?;
        match (self, selected) {
            (target @ Self::Unselected, selected) => *target = selected,
            (Self::Hybrid, Self::Hybrid) | (Self::Internal, Self::Internal) => {}
            (
                Self::Usb { device_handle },
                Self::Usb {
                    device_handle: selected_handle,
                },
            ) => match (device_handle.as_ref(), selected_handle) {
                (Some(current), Some(selected)) if current != &selected => {
                    return Err(FidoOperationTargetError::ChangedUsbDevice);
                }
                (None, Some(selected)) => *device_handle = Some(selected),
                _ => {}
            },
            _ => return Err(FidoOperationTargetError::ChangedTransport),
        }
        Ok(())
    }

    fn from_result(
        transport: &AuthenticatorTransport,
        usb_device_handle: Option<&UsbHidDeviceHandle>,
    ) -> Result<Self, FidoOperationTargetError> {
        if transport == &AuthenticatorTransport::usb() {
            Ok(Self::Usb {
                device_handle: usb_device_handle.cloned(),
            })
        } else if transport == &AuthenticatorTransport::hybrid() {
            if usb_device_handle.is_some() {
                Err(FidoOperationTargetError::UnexpectedUsbDeviceHandle)
            } else {
                Ok(Self::Hybrid)
            }
        } else if transport == &AuthenticatorTransport::internal() {
            if usb_device_handle.is_some() {
                Err(FidoOperationTargetError::UnexpectedUsbDeviceHandle)
            } else {
                Ok(Self::Internal)
            }
        } else {
            Err(FidoOperationTargetError::UnsupportedTransport)
        }
    }
}

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum FidoOperationTargetError {
    #[error("FIDO result used an unsupported authenticator transport")]
    UnsupportedTransport,
    #[error("FIDO result associated a USB device handle with a non-USB transport")]
    UnexpectedUsbDeviceHandle,
    #[error("FIDO result changed the selected USB device")]
    ChangedUsbDevice,
    #[error("FIDO result changed the selected transport")]
    ChangedTransport,
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "FidoOperationTarget::from_hints" {
            case "Uses only an unambiguous supported hint" {
                verify "derive a target from one route and leave absent or ambiguous routes unselected" {
                    assert_eq!(
                        FidoOperationTarget::from_hints(&[PublicKeyCredentialHint::security_key()]),
                        FidoOperationTarget::Usb { device_handle: None }
                    );
                    assert_eq!(
                        FidoOperationTarget::from_hints(&[PublicKeyCredentialHint::hybrid()]),
                        FidoOperationTarget::Hybrid
                    );
                    assert_eq!(
                        FidoOperationTarget::from_hints(&[PublicKeyCredentialHint::client_device()]),
                        FidoOperationTarget::Internal
                    );
                    assert_eq!(
                        FidoOperationTarget::from_hints(&[]),
                        FidoOperationTarget::Unselected
                    );
                    assert_eq!(
                        FidoOperationTarget::from_hints(&[
                            PublicKeyCredentialHint::security_key(),
                            PublicKeyCredentialHint::hybrid(),
                        ]),
                        FidoOperationTarget::Unselected
                    );
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "FidoOperationTarget::with_usb_device_handle" {
            case "Rejects a USB device combined with a non-USB route" {
                verify "preserve route and device consistency" {
                    let handle = UsbHidDeviceHandle::new(b"selected-key".to_vec());
                    assert_eq!(
                        FidoOperationTarget::Unselected
                            .with_usb_device_handle(Some(handle.clone()))
                            .unwrap(),
                        FidoOperationTarget::Usb {
                            device_handle: Some(handle.clone()),
                        }
                    );
                    assert!(
                        FidoOperationTarget::Hybrid
                            .with_usb_device_handle(Some(handle.clone()))
                            .is_err()
                    );
                    assert!(
                        FidoOperationTarget::Internal
                            .with_usb_device_handle(Some(handle))
                            .is_err()
                    );
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "FidoOperationTarget::remember" {
            case "Learns one USB device without allowing a later change" {
                verify "retain the first successful route and device" {
                    let mut target = FidoOperationTarget::Unselected;
                    target.remember(&AuthenticatorTransport::usb(), None).unwrap();
                    let selected = UsbHidDeviceHandle::new(b"selected-key".to_vec());
                    target
                        .remember(&AuthenticatorTransport::usb(), Some(&selected))
                        .unwrap();
                    target.remember(&AuthenticatorTransport::usb(), None).unwrap();
                    assert_eq!(target.usb_device_handle(), Some(&selected));

                    let other = UsbHidDeviceHandle::new(b"other-key".to_vec());
                    assert_eq!(
                        target.remember(&AuthenticatorTransport::usb(), Some(&other)),
                        Err(FidoOperationTargetError::ChangedUsbDevice)
                    );
                    assert_eq!(target.usb_device_handle(), Some(&selected));
                    assert_eq!(
                        target.remember(&AuthenticatorTransport::hybrid(), None),
                        Err(FidoOperationTargetError::ChangedTransport)
                    );
                    assert_eq!(target.usb_device_handle(), Some(&selected));
                }
            }

            case "Supports the Internal route without accepting inconsistent results" {
                verify "track Internal separately from external routes" {
                    let mut target = FidoOperationTarget::Unselected;
                    target
                        .remember(&AuthenticatorTransport::internal(), None)
                        .unwrap();
                    assert_eq!(target, FidoOperationTarget::Internal);
                    assert_eq!(target.hints(), [PublicKeyCredentialHint::client_device()]);

                    let handle = UsbHidDeviceHandle::new(b"usb-key".to_vec());
                    assert_eq!(
                        FidoOperationTarget::Unselected.remember(
                            &AuthenticatorTransport::hybrid(),
                            Some(&handle),
                        ),
                        Err(FidoOperationTargetError::UnexpectedUsbDeviceHandle)
                    );
                    assert_eq!(
                        FidoOperationTarget::Unselected.remember(
                            &AuthenticatorTransport::nfc(),
                            None,
                        ),
                        Err(FidoOperationTargetError::UnsupportedTransport)
                    );
                }
            }
        }
    }
}
