use crate::access_control::{PivAccessControl, PivAccessSettings};
use crate::key::PivKeyStorage;
use crate::operation::OperationContext;
use crate::{PivError, PivInteractionHandler, PivKeyAlgorithm, PivPublicKey, PivSignature};
use std::time::SystemTime;
use tokio_util::sync::CancellationToken;
use yubikit::{
    core::{Version, set_override_version},
    management::ManagementSession,
    piv::PivSession,
    platform::pcsc::PcscSmartCardConnection,
    smartcard::SmartCardConnection,
};

/// Exclusive access to a USB YubiKey inside [`PivDevice::use_session`](crate::PivDevice::use_session).
pub struct PivDeviceSession {
    session: PivSession<Box<dyn SmartCardConnection + Send>>,
}

impl PivDeviceSession {
    pub(super) fn open(reader: &str) -> Result<Self, PivError> {
        #[cfg(feature = "test-support")]
        if let Some(connect) = crate::piv_client::TEST_READER.get() {
            return Self::from_connection(connect()?);
        }
        // Hold exclusive access across inspection and generation. Do not fall back to shared access.
        let connection = PcscSmartCardConnection::new(reader, true).map_err(PivError::backend)?;
        Self::from_connection(Box::new(connection))
    }

    fn from_connection(connection: Box<dyn SmartCardConnection + Send>) -> Result<Self, PivError> {
        // YubiKit's development firmware override is process-wide. Serialize *all*
        // PIV initialization, including the initial unpatched version probe.
        static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _init = INIT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut session = PivSession::new(connection).map_err(|(err, _)| err)?;
        if session.version() == Version(0, 0, 1) {
            session = Self::reopen_development_session(session)?;
        }
        if session.version() < Version(5, 3, 0) {
            return Err(PivError::UnsupportedFirmware);
        }
        Ok(Self { session })
    }

    /// List Keyringd public keys without a PIN or management key.
    pub fn list_keys(&mut self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        PivKeyStorage::new(&mut self.session).list_keys()
    }

    /// Create a key and its certificate. If all credentials have factory values,
    /// request the owner's consent and a new PIN before changing shared settings.
    pub fn create_key(
        &mut self,
        algorithm: PivKeyAlgorithm,
        handler: &dyn PivInteractionHandler,
        cancellation: &CancellationToken,
    ) -> Result<PivPublicKey, PivError> {
        OperationContext::new(handler, cancellation).run(|context| {
            let slot = PivKeyStorage::new(&mut self.session).find_empty_slot()?;
            let serial = self.read_serial()?;
            let settings = PivAccessSettings::read(&mut self.session)?;
            let mut access = PivAccessControl::new(&mut self.session);
            let pin = if settings.has_all_factory_defaults() {
                let pin = context.request_new_pin()?;
                access.set_up_access_control(serial, &settings, &pin, cancellation)?;
                pin
            } else {
                let pin = context.request_pin(settings.has_any_factory_default())?;
                access.authenticate_for_key_creation(serial, &settings, &pin)?;
                pin
            };
            context.check_cancellation()?;
            let mut storage = PivKeyStorage::new(&mut self.session);
            if !storage.is_slot_empty(slot)? {
                return Err(PivError::Changed);
            }
            context.check_cancellation()?;
            storage.generate_key(slot, algorithm, &pin)
        })
    }

    /// Locate the key before prompting for a PIN. The caller verifies the signature.
    pub fn sign(
        &mut self,
        key: &PivPublicKey,
        message: &[u8],
        handler: &dyn PivInteractionHandler,
        cancellation: &CancellationToken,
    ) -> Result<PivSignature, PivError> {
        if cancellation.is_cancelled() {
            return Err(PivError::Cancelled);
        }
        let slot = PivKeyStorage::new(&mut self.session).find_key_slot(key)?;
        OperationContext::new(handler, cancellation).run(|context| {
            let algorithm = key.algorithm();
            let digest = algorithm.digest(message);
            let pin = context.request_pin(false)?;
            self.session.verify_pin(&pin)?;
            context.check_cancellation()?;
            let der = self.session.sign(slot, algorithm.key_type(), &digest)?;
            PivSignature::from_der(algorithm, &der).map_err(PivError::InvalidSignature)
        })
    }

    pub(super) fn read_serial(&mut self) -> Result<u32, PivError> {
        Ok(self.session.get_serial()?)
    }

    // Called under INIT because YubiKit's version override is process-wide.
    fn reopen_development_session(
        session: PivSession<Box<dyn SmartCardConnection + Send>>,
    ) -> Result<PivSession<Box<dyn SmartCardConnection + Send>>, PivError> {
        // ManagementSession resolves the placeholder from the version qualifier.
        // Reuse the exclusive connection so it cannot describe another reader.
        let management = ManagementSession::new(session.into_connection())
            .map_err(|(err, _)| PivError::backend(err))?;
        let version = management.version();
        if version < Version(5, 3, 0) {
            return Err(PivError::UnsupportedFirmware);
        }
        // There is no clear API. Mapping the placeholder to itself restores
        // normal behavior even when PIV initialization fails or unwinds.
        struct ResetVersion;
        impl Drop for ResetVersion {
            fn drop(&mut self) {
                set_override_version(Version(0, 0, 1));
            }
        }
        let _reset = ResetVersion;
        set_override_version(version);
        let session = PivSession::new(management.into_connection()).map_err(|(err, _)| err)?;
        if session.version() != version {
            return Err(PivError::Changed);
        }
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    struct TestPin;

    impl PivInteractionHandler for TestPin {
        fn request_pin(&self, _: crate::PinInteraction) -> Result<PivPin, PivError> {
            Ok(PivPin::new("654321")?)
        }

        fn request_new_pin(&self, _: crate::NewPinInteraction) -> Result<PivPin, PivError> {
            Ok(PivPin::new("654321")?)
        }
    }

    keyringd_testkit::scenario! {
        group "Virtual PIV card" {
            case "Enroll two keys on the same YubiKit session" {
                verify "recover both certificates and verify each signature" {
                    let mut session = PivDeviceSession::from_connection(
                        Box::new(keyringd_test_piv::Card::new(42))
                    ).unwrap();
                    let cancel = CancellationToken::new();
                    for algorithm in [PivKeyAlgorithm::EccP256, PivKeyAlgorithm::EccP384] {
                        session.create_key(algorithm, &TestPin, &cancel).unwrap();
                    }
                    let keys = session.list_keys().unwrap();
                    assert_eq!(keys.len(), 2);
                    for (key, _) in keys {
                        let signature = session.sign(&key, b"message", &TestPin, &cancel).unwrap();
                        key.verify(b"message", &signature).unwrap();
                    }
                }
            }
        }
    }

    use super::*;
    use p256::elliptic_curve::sec1::ToSec1Point;
    use yubikit::core::{Connection, Transport};
    use yubikit::piv::{PivPin, Slot};
    use yubikit::smartcard::SmartCardError;

    #[derive(Debug)]
    struct DevelopmentCard {
        version: [u8; 3],
        fail_metadata: bool,
        selected_management: bool,
    }

    impl DevelopmentCard {
        fn new(version: [u8; 3]) -> Self {
            Self {
                version,
                fail_metadata: false,
                selected_management: false,
            }
        }
    }

    impl Connection for DevelopmentCard {
        type Error = SmartCardError;
        fn close(&mut self) {}
    }

    impl SmartCardConnection for DevelopmentCard {
        fn transport(&self) -> Transport {
            Transport::Usb
        }
        fn send_and_receive(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), SmartCardError> {
            use yubikit::smartcard::Aid;
            match apdu[1] {
                0xa4 => {
                    self.selected_management = apdu[5..].starts_with(Aid::MANAGEMENT);
                    if self.selected_management {
                        Ok((b"0.0.1".to_vec(), 0x9000))
                    } else {
                        assert!(apdu[5..].starts_with(Aid::PIV));
                        Ok((vec![], 0x9000))
                    }
                }
                0x1d if self.selected_management => {
                    let [major, minor, patch] = self.version;
                    // USB capabilities, placeholder, and beta firmware qualifier.
                    Ok((
                        vec![
                            22, 1, 2, 0, 0x10, 5, 3, 0, 0, 1, 0x19, 11, 1, 3, major, minor, patch,
                            2, 1, 1, 3, 1, 0,
                        ],
                        0x9000,
                    ))
                }
                0xfd if !self.selected_management => Ok((vec![0, 0, 1], 0x9000)),
                0xf7 if self.fail_metadata => Ok((vec![], 0x6982)),
                0xf7 if !self.selected_management => Ok((vec![2, 2, 0, 0], 0x9000)),
                0xf8 if !self.selected_management => Ok((42u32.to_be_bytes().to_vec(), 0x9000)),
                _ => panic!("unexpected command {apdu:x?}"),
            }
        }
    }

    struct NoPrompt;

    impl PivInteractionHandler for NoPrompt {
        fn request_pin(&self, _: crate::PinInteraction) -> Result<PivPin, PivError> {
            panic!("unexpected PIN prompt")
        }

        fn request_new_pin(&self, _: crate::NewPinInteraction) -> Result<PivPin, PivError> {
            panic!("unexpected PIN setup")
        }
    }

    #[derive(Debug)]
    struct Card {
        allow_empty: bool,
    }

    impl Card {
        fn session(allow_empty: bool) -> PivDeviceSession {
            PivDeviceSession::from_connection(Box::new(Self { allow_empty })).unwrap()
        }
    }

    impl Connection for Card {
        type Error = SmartCardError;
        fn close(&mut self) {}
    }
    impl SmartCardConnection for Card {
        fn transport(&self) -> Transport {
            Transport::Usb
        }
        fn send_and_receive(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), SmartCardError> {
            // Exercise the real YubiKit decoders. Only metadata and data reads are allowed.
            match (apdu[1], apdu[3]) {
                (0xa4, _) => Ok((vec![], 0x9000)),
                (0xfd, _) => Ok((vec![5, 7, 2], 0x9000)),
                (0xf7, 0x9b) => Ok((vec![2, 2, 0, 0], 0x9000)),
                (0xf7, 0x82) => Ok((vec![], 0x6982)),
                (0xf7, 0x83) => Ok((vec![0xff], 0x9000)),
                (0xf7, 0x84..=0x95) => Ok((vec![], 0x6a88)),
                (0xcb, _) if apdu.windows(3).any(|v| v == [0x5f, 0xc1, 0x0f]) => {
                    Ok((vec![0x53, 1, 0], 0x9000))
                }
                (0xcb, _) if self.allow_empty => Ok((vec![], 0x6a82)),
                (0xcb, _) => Ok((vec![], 0x6982)),
                _ => panic!("unexpected command {apdu:x?}"),
            }
        }
    }

    keyringd_testkit::scenario! {
        group "list_keys" {
            case "A slot cannot be read" {
                verify "skip missing or malformed records but report card access errors" {
                    assert!(Card::session(true).list_keys().unwrap().is_empty());
                    let error = Card::session(false).list_keys().unwrap_err();
                    assert!(matches!(error, PivError::Backend(_)));
                }
            }
        }

        group "PivDeviceSession::open" {
            case "Development devices report a placeholder PIV version" {
                verify "resolve each card independently and reset the override after success and failure" {
                    let mut session = PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([6, 0, 0]))).unwrap();
                    assert_eq!(session.session.version(), Version(6, 0, 0));
                    assert_eq!(session.read_serial().unwrap(), 42);
                    assert!(PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([5, 2, 9]))).is_err());
                    let mut card = DevelopmentCard::new([6, 0, 0]);
                    card.fail_metadata = true;
                    assert!(PivDeviceSession::from_connection(Box::new(card)).is_err());
                    assert!(PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([0, 0, 1]))).is_err());
                    let second = PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([5, 7, 2]))).unwrap();
                    assert_eq!(second.session.version(), Version(5, 7, 2));
                    let production = PivDeviceSession::from_connection(Box::new(Card { allow_empty: true })).unwrap();
                    assert_eq!(production.session.version(), Version(5, 7, 2));
                }
            }
        }
        group "sign" {
            case "The requested key is missing" {
                verify "report a missing key without prompting for a PIN" {
                    let point = p256::AffinePoint::GENERATOR.to_sec1_point(false);
                    let key = PivPublicKey::new(point.as_bytes().to_vec()).unwrap();
                    let result = Card::session(true).sign(&key, b"message", &NoPrompt, &CancellationToken::new());
                    assert!(matches!(result, Err(PivError::KeyNotFound)));
                }
            }
        }

        group "find_empty_slot" {
            case "Skips unreadable slots and orphaned certificates" {
                verify "require both absence responses before selecting a retired slot" {
                    let mut session = Card::session(true);
                    assert_eq!(PivKeyStorage::new(&mut session.session).find_empty_slot().unwrap(), Slot::Retired4);
                    let mut session = Card::session(false);
                    assert!(matches!(PivKeyStorage::new(&mut session.session).find_empty_slot(), Err(PivError::Backend(_))));
                }
            }
        }
    }
}
