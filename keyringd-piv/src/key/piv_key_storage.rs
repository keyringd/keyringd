use super::keyringd_certificate_profile::KeyringdCertificateProfile;
use crate::{PivError, PivKeyAlgorithm, PivPublicKey};
use anyhow::ensure;
use std::time::SystemTime;
use yubikit::{
    keys::PublicKey,
    piv::{
        ObjectId, PinPolicy, PivError as YubiKitError, PivPin, PivSession, PivSigner, Slot,
        TouchPolicy,
    },
    smartcard::{SmartCardConnection, SmartCardError, Sw},
};

/// Finds and generates Keyringd keys and manages their certificates on an open PIV session.
pub(crate) struct PivKeyStorage<'a, C: SmartCardConnection> {
    session: &'a mut PivSession<C>,
}

impl<'a, C: SmartCardConnection> PivKeyStorage<'a, C> {
    pub(crate) fn new(session: &'a mut PivSession<C>) -> Self {
        Self { session }
    }

    pub(crate) fn list_keys(&mut self) -> Result<Vec<(PivPublicKey, SystemTime)>, PivError> {
        let mut keys = Vec::new();
        for slot in Self::retired_slots() {
            if let Some(entry) = self.read_candidate(slot)? {
                keys.push(entry);
            }
        }
        Ok(keys)
    }

    pub(crate) fn find_empty_slot(&mut self) -> Result<Slot, PivError> {
        let mut failure = None;
        for slot in Self::retired_slots() {
            match self.is_slot_empty(slot) {
                Ok(true) => return Ok(slot),
                Ok(false) => {}
                // A slot may be inaccessible while another is usable.
                Err(error) => failure = Some(error),
            }
        }
        Err(failure.unwrap_or(PivError::NoEmptySlot))
    }

    pub(crate) fn find_key_slot(&mut self, key: &PivPublicKey) -> Result<Slot, PivError> {
        for slot in Self::retired_slots() {
            if let Some((candidate, _)) = self.read_candidate(slot)?
                && &candidate == key
            {
                return Ok(slot);
            }
        }
        Err(PivError::KeyNotFound)
    }

    pub(crate) fn is_slot_empty(&mut self, slot: Slot) -> Result<bool, PivError> {
        if !Self::is_not_found_response(
            self.session.get_slot_metadata(slot),
            Sw::ReferenceDataNotFound,
        )? {
            return Ok(false);
        }
        Self::is_not_found_response(
            self.session.get_object(ObjectId::from_slot(slot)),
            Sw::FileNotFound,
        )
    }

    pub(crate) fn generate_key(
        &mut self,
        slot: Slot,
        algorithm: PivKeyAlgorithm,
        pin: &PivPin,
    ) -> Result<PivPublicKey, PivError> {
        let generated = self
            .session
            .generate_key(
                slot,
                algorithm.key_type(),
                PinPolicy::Always,
                TouchPolicy::Always,
            )
            .map_err(|source| PivError::GenerationUnconfirmed {
                slot: slot as u8,
                source: source.into(),
            })?;
        // Never delete or retry generation after an ambiguous failure.
        self.issue_and_store_certificate(slot, algorithm, &generated, pin)
            .map_err(|source| PivError::CertificateSetup {
                slot: slot as u8,
                source: source.into(),
            })
    }

    fn issue_and_store_certificate(
        &mut self,
        slot: Slot,
        algorithm: PivKeyAlgorithm,
        generated: &PublicKey,
        pin: &PivPin,
    ) -> anyhow::Result<PivPublicKey> {
        let spki = generated.to_spki()?;
        self.session.verify_pin(pin)?;
        let signer = PivSigner::new(
            self.session,
            slot,
            algorithm.key_type(),
            algorithm.hash_algorithm(),
            &spki,
        );
        let cert = KeyringdCertificateProfile::issue(&spki, &signer)?;
        ensure!(self.read_slot_spki(slot)? == spki, "unexpected PIV key");
        KeyringdCertificateProfile::verify(&spki, &cert)?;
        self.session.put_certificate(slot, &cert, false)?;
        self.read_key(slot).map(|(key, _)| key)
    }

    fn retired_slots() -> impl Iterator<Item = Slot> {
        (0x82..=0x95).filter_map(Slot::from_u8)
    }

    fn read_candidate(
        &mut self,
        slot: Slot,
    ) -> Result<Option<(PivPublicKey, SystemTime)>, PivError> {
        match self.read_key(slot) {
            Ok(entry) => Ok(Some(entry)),
            Err(error) if Self::is_connection_failure(&error) => Err(PivError::backend(error)),
            Err(_) => Ok(None),
        }
    }

    fn read_key(&mut self, slot: Slot) -> anyhow::Result<(PivPublicKey, SystemTime)> {
        let cert = self.session.get_certificate(slot)?;
        let spki = self.read_slot_spki(slot)?;
        KeyringdCertificateProfile::verify(&spki, &cert)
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

    fn is_not_found_response<T>(
        result: Result<T, YubiKitError>,
        expected: Sw,
    ) -> Result<bool, PivError> {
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

    fn read_slot_spki(&mut self, slot: Slot) -> anyhow::Result<Vec<u8>> {
        let metadata = self.session.get_slot_metadata(slot)?;
        ensure!(
            metadata.generated
                && metadata.pin_policy == PinPolicy::Always
                && metadata.touch_policy == TouchPolicy::Always,
            "unexpected PIV key policy"
        );
        ensure!(
            PivKeyAlgorithm::supports(metadata.key_type),
            "unexpected PIV key"
        );
        Ok(metadata.public_key.to_spki()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x509_cert::{builder::Builder, der::Encode, spki::EncodePublicKey};
    use yubikit::{
        __internal::tlv::tlv_encode,
        core::{Connection, Transport},
        piv::KeyType,
    };

    #[derive(Debug)]
    struct Card {
        certificate: Option<Vec<u8>>,
        point: Vec<u8>,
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
            let response = match (apdu[1], apdu[3]) {
                (0xa4, _) => vec![],
                (0xfd, _) => vec![5, 7, 2],
                (0xf7, 0x9b) => vec![2, 2, 0, 0],
                (0xcb, _) => {
                    let cert = self
                        .certificate
                        .take()
                        .expect("unexpected second certificate read");
                    tlv_encode(0x53, &tlv_encode(0x70, &cert))
                }
                (0xf7, 0x82) => {
                    let mut metadata = vec![1, 1, KeyType::EccP256 as u8, 2, 2, 3, 2, 3, 1, 1];
                    metadata.extend(tlv_encode(4, &tlv_encode(0x86, &self.point)));
                    metadata
                }
                _ => panic!("unexpected command {apdu:x?}"),
            };
            Ok((response, 0x9000))
        }
    }

    keyringd_testkit::scenario! {
        group "PivKeyStorage::find_key_slot" {
            case "The first slot contains the requested key" {
                verify "return without reading another certificate or rescanning the match" {
                    let signer = p256::ecdsa::SigningKey::from_slice(&[9; 32]).unwrap();
                    let public = signer.verifying_key();
                    let spki = public.to_public_key_der().unwrap();
                    let certificate = KeyringdCertificateProfile::builder(spki.as_bytes()).unwrap()
                        .build::<_, p256::ecdsa::DerSignature>(&signer).unwrap().to_der().unwrap();
                    let point = public.to_sec1_point(false).as_bytes().to_vec();
                    let key = PivPublicKey::new(point.clone()).unwrap();
                    let mut session = PivSession::new(Card { certificate: Some(certificate), point }).unwrap();
                    assert_eq!(PivKeyStorage::new(&mut session).find_key_slot(&key).unwrap(), Slot::Retired1);
                }
            }
        }
    }
}
