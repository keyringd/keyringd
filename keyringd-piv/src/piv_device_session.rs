use crate::keyringd_certificate_profile::KeyringdCertificateProfile;
use crate::operation_context::OperationContext;
use crate::piv_credential_manager::PivCredentialManager;
use crate::{PivError, PivInteractionHandler, PivKeyAlgorithm, PivPublicKey, PivSignature};
use anyhow::ensure;
use sha2::{Digest, Sha256, Sha384};
use std::time::SystemTime;
use yubikit::{
    core::{Version, set_override_version},
    keys::PublicKey,
    management::ManagementSession,
    piv::{
        HashAlgorithm, KeyType, ObjectId, PinPolicy, PivError as YubiKitError, PivPin, PivSession,
        PivSigner, Slot, TouchPolicy,
    },
    platform::pcsc::PcscSmartCardConnection,
    smartcard::{SmartCardConnection, SmartCardError, Sw},
};

/// Exclusive access to a USB YubiKey inside [`PivDevice::use_session`](crate::PivDevice::use_session).
pub struct PivDeviceSession {
    piv: PivSession<Box<dyn SmartCardConnection + Send>>,
}

impl PivDeviceSession {
    pub(super) fn open(reader: &str) -> Result<Self, PivError> {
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
            session = PivSession::new(management.into_connection()).map_err(|(err, _)| err)?;
            if session.version() != version {
                return Err(PivError::Changed);
            }
        }
        if session.version() < Version(5, 3, 0) {
            return Err(PivError::UnsupportedFirmware);
        }
        Ok(Self { piv: session })
    }

    pub(super) fn serial(&mut self) -> Result<u32, PivError> {
        Ok(self.piv.get_serial()?)
    }

    /// List Keyringd public keys without a PIN or management key.
    pub fn list_keys(&mut self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        Ok(self
            .scan()?
            .into_iter()
            .map(|(_, key, time)| (key, time))
            .collect())
    }

    /// Offer first-use setup only for factory credentials and with the owner's consent.
    pub fn create_key(
        &mut self,
        algorithm: PivKeyAlgorithm,
        handler: &dyn PivInteractionHandler,
        check: impl Fn() -> Result<(), PivError>,
    ) -> Result<PivPublicKey, PivError> {
        OperationContext::run(handler, |context| {
            let slot = self.find_empty_slot()?;
            let serial = self.serial()?;
            let pin = PivCredentialManager::new(&mut self.piv)
                .authorize_key_creation(serial, context, &check)?;
            check()?;
            self.generate(algorithm, slot, pin)
        })
    }

    fn generate(
        &mut self,
        algorithm: PivKeyAlgorithm,
        slot: Slot,
        pin: PivPin,
    ) -> Result<PivPublicKey, PivError> {
        let (kind, hash) = match algorithm {
            PivKeyAlgorithm::EccP256 => (KeyType::EccP256, HashAlgorithm::Sha256),
            PivKeyAlgorithm::EccP384 => (KeyType::EccP384, HashAlgorithm::Sha384),
        };
        let generated = self
            .piv
            .generate_key(slot, kind, PinPolicy::Always, TouchPolicy::Always)
            .map_err(|source| PivError::GenerationUnconfirmed {
                slot: slot as u8,
                source: source.into(),
            })?;
        // Never delete or retry generation after an ambiguous failure.
        self.install_certificate(slot, kind, hash, &generated, &pin)
            .map_err(|source| PivError::CertificateSetup {
                slot: slot as u8,
                source: source.into(),
            })
    }

    /// Decode the signature returned by the device. The caller must verify it.
    /// A missing key returns an error before requesting a PIN.
    pub fn sign(
        &mut self,
        key: &PivPublicKey,
        message: &[u8],
        handler: &dyn PivInteractionHandler,
    ) -> Result<PivSignature, PivError> {
        OperationContext::run(handler, |context| {
            self.sign_in_operation(key, message, context)
        })
    }

    pub(super) fn sign_in_operation(
        &mut self,
        key: &PivPublicKey,
        message: &[u8],
        context: &mut OperationContext<'_>,
    ) -> Result<PivSignature, PivError> {
        let (slot, _, _) = self
            .scan()?
            .into_iter()
            .find(|(_, candidate, _)| candidate == key)
            .ok_or(PivError::KeyNotFound)?;
        if &self.read_key_from_slot(slot).map_err(PivError::backend)?.0 != key {
            return Err(PivError::Changed);
        }
        let (kind, digest) = match key.algorithm() {
            PivKeyAlgorithm::EccP256 => (KeyType::EccP256, Sha256::digest(message).to_vec()),
            PivKeyAlgorithm::EccP384 => (KeyType::EccP384, Sha384::digest(message).to_vec()),
        };
        self.piv.verify_pin(&context.request_pin(false)?)?;
        let der = self.piv.sign(slot, kind, &digest)?;
        PivSignature::from_der(key.algorithm(), &der).map_err(PivError::InvalidSignature)
    }

    fn install_certificate(
        &mut self,
        slot: Slot,
        kind: KeyType,
        hash: HashAlgorithm,
        generated: &PublicKey,
        pin: &PivPin,
    ) -> anyhow::Result<PivPublicKey> {
        let spki = generated.to_spki()?;
        self.piv.verify_pin(pin)?;
        let signer = PivSigner::new(&mut self.piv, slot, kind, hash, &spki);
        let cert = KeyringdCertificateProfile::issue(&spki, &signer)?;
        ensure!(self.slot_spki(slot)? == spki, "unexpected PIV key");
        KeyringdCertificateProfile::verify(&spki, &cert)?;
        self.piv.put_certificate(slot, &cert, false)?;
        self.read_key_from_slot(slot).map(|(key, _)| key)
    }

    fn scan(&mut self) -> Result<Vec<(Slot, PivPublicKey, SystemTime)>, PivError> {
        let mut keys = Vec::new();
        for slot in Self::retired_slots() {
            match self.read_key_from_slot(slot) {
                Ok((key, time)) => keys.push((slot, key, time)),
                Err(error) if Self::is_connection_failure(&error) => {
                    return Err(PivError::backend(error));
                }
                Err(_) => continue,
            }
        }
        Ok(keys)
    }

    // Ignore missing or foreign records, but propagate communication failures.
    fn is_connection_failure(error: &anyhow::Error) -> bool {
        match error.downcast_ref::<YubiKitError>() {
            Some(YubiKitError::Connection(SmartCardError::Apdu { sw, .. })) => !matches!(
                Sw::from_u16(*sw),
                Some(Sw::FileNotFound | Sw::ReferenceDataNotFound)
            ),
            Some(YubiKitError::Connection(_)) => true,
            _ => false,
        }
    }

    fn retired_slots() -> impl Iterator<Item = Slot> {
        (0x82..=0x95).filter_map(Slot::from_u8)
    }

    fn find_empty_slot(&mut self) -> Result<Slot, PivError> {
        let mut failure = None;
        for slot in Self::retired_slots() {
            match self.slot_is_empty(slot) {
                Ok(true) => return Ok(slot),
                Ok(false) => {}
                // A slot may be inaccessible while another is usable.
                Err(error) => failure = Some(error),
            }
        }
        Err(failure.unwrap_or(PivError::NoEmptySlot))
    }

    fn slot_is_empty(&mut self, slot: Slot) -> Result<bool, PivError> {
        if !Self::is_absent(self.piv.get_slot_metadata(slot), Sw::ReferenceDataNotFound)? {
            return Ok(false);
        }
        Self::is_absent(
            self.piv.get_object(ObjectId::from_slot(slot)),
            Sw::FileNotFound,
        )
    }

    fn is_absent<T>(result: Result<T, YubiKitError>, expected: Sw) -> Result<bool, PivError> {
        match result {
            Ok(_) => Ok(false),
            Err(YubiKitError::Connection(SmartCardError::Apdu { sw, data }))
                if sw == expected as u16 && data.is_empty() =>
            {
                Ok(true)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn slot_spki(&mut self, slot: Slot) -> anyhow::Result<Vec<u8>> {
        let metadata = self.piv.get_slot_metadata(slot)?;
        ensure!(
            metadata.generated
                && metadata.pin_policy == PinPolicy::Always
                && metadata.touch_policy == TouchPolicy::Always,
            "unexpected PIV key policy"
        );
        ensure!(
            matches!(metadata.key_type, KeyType::EccP256 | KeyType::EccP384),
            "unexpected PIV key"
        );
        Ok(metadata.public_key.to_spki()?)
    }

    fn read_key_from_slot(&mut self, slot: Slot) -> anyhow::Result<(PivPublicKey, SystemTime)> {
        let cert = self.piv.get_certificate(slot)?;
        let spki = self.slot_spki(slot)?;
        KeyringdCertificateProfile::verify(&spki, &cert)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::elliptic_curve::sec1::ToSec1Point;
    use yubikit::core::{Connection, Transport};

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
        fn request_new_pin(
            &self,
            _: crate::NewPinInteraction,
        ) -> Result<crate::NewPivPin, PivError> {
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
                    assert_eq!(session.piv.version(), Version(6, 0, 0));
                    assert_eq!(session.serial().unwrap(), 42);
                    assert!(PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([5, 2, 9]))).is_err());
                    let mut card = DevelopmentCard::new([6, 0, 0]);
                    card.fail_metadata = true;
                    assert!(PivDeviceSession::from_connection(Box::new(card)).is_err());
                    assert!(PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([0, 0, 1]))).is_err());
                    let second = PivDeviceSession::from_connection(Box::new(DevelopmentCard::new([5, 7, 2]))).unwrap();
                    assert_eq!(second.piv.version(), Version(5, 7, 2));
                    let production = PivDeviceSession::from_connection(Box::new(Card { allow_empty: true })).unwrap();
                    assert_eq!(production.piv.version(), Version(5, 7, 2));
                }
            }
        }
        group "sign" {
            case "The requested key is missing" {
                verify "report a missing key without prompting for a PIN" {
                    let point = p256::AffinePoint::GENERATOR.to_sec1_point(false);
                    let key = PivPublicKey::new(point.as_bytes().to_vec()).unwrap();
                    let error = Card::session(true).sign(&key, b"message", &NoPrompt).unwrap_err();
                    assert!(matches!(error, PivError::KeyNotFound));
                }
            }
        }

        group "find_empty_slot" {
            case "Skips unreadable slots and orphaned certificates" {
                verify "require both absence responses before selecting a retired slot" {
                    let mut session = Card::session(true);
                    assert_eq!(session.find_empty_slot().unwrap(), Slot::Retired4);
                    let mut session = Card::session(false);
                    assert!(matches!(session.find_empty_slot(), Err(PivError::Backend(_))));
                    assert_eq!(PivDeviceSession::retired_slots().count(), 20);
                }
            }
        }
    }
}
