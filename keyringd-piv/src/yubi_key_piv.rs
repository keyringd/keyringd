use crate::PivCurve;
use crate::recovery_certificate::RecoveryCertificate;
use anyhow::{Context, Result, ensure};
use keyringd_core::application::PivFailure;
use keyringd_core::{model::roaming_key::PivKey, service::PivService};
use sha2::{Digest, Sha256, Sha384};
use x509_cert::{
    SubjectPublicKeyInfo,
    builder::Builder,
    der::{Decode, Encode},
};
use yubikit::{
    core::{Version, set_override_version},
    management::ManagementSession,
    piv::{
        KeyType, ManagementKey, PinPolicy, PivError, PivPin, PivSession, PivSignature, PivSigner,
        Slot, TouchPolicy,
    },
    piv_util,
    platform::pcsc::PcscSmartCardConnection,
    smartcard::{SmartCardError, Sw},
};
use yubikit::{piv::ObjectId, platform::pcsc::is_reader_usb, smartcard::SmartCardConnection};
use zeroize::Zeroizing;

type Session = PivSession<PcscSmartCardConnection>;

/// The caller selects the reader and token. PINs are requested only after checking the token.
pub struct YubiKeyPiv {
    reader: String,
    serial: u32,
    pin: Box<dyn Fn() -> Result<PivPin> + Send + Sync>,
}

impl YubiKeyPiv {
    pub fn new(
        reader: String,
        serial: u32,
        pin: impl Fn() -> Result<PivPin> + Send + Sync + 'static,
    ) -> Self {
        Self {
            reader,
            serial,
            pin: Box::new(pin),
        }
    }

    /// Read the serial for a selected USB reader without requesting a PIN.
    pub fn reader_serial(reader: &str) -> Result<u32> {
        Ok(open(reader)?.get_serial()?)
    }

    fn session(&self) -> Result<Session> {
        let mut session = open(&self.reader)?;
        ensure!(session.get_serial()? == self.serial, PivFailure::Changed);
        Ok(session)
    }
}

fn open(reader: &str) -> Result<Session> {
    ensure!(is_reader_usb(reader), "expected a Yubico USB reader");
    // Hold exclusive access across inspection and generation. Do not fall back to shared access.
    let connection = PcscSmartCardConnection::new(reader, true)?;
    open_session(connection)
}

const DEV_VERSION: Version = Version(0, 0, 1);

fn open_session<C: SmartCardConnection + 'static>(connection: C) -> Result<PivSession<C>> {
    // YubiKit's development firmware override is process-wide. Serialize *all*
    // PIV initialization, including the initial unpatched version probe.
    static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _init = INIT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut session = PivSession::new(connection).map_err(|(err, _)| err)?;
    if session.version() == DEV_VERSION {
        // ManagementSession resolves the placeholder from the version qualifier.
        // Reuse the exclusive connection so it cannot describe another reader.
        let management =
            ManagementSession::new(session.into_connection()).map_err(|(err, _)| err)?;
        let version = management.version();
        ensure!(
            version >= Version(5, 3, 0),
            "PIV slot metadata requires firmware 5.3 or later"
        );
        // There is no clear API. Mapping the placeholder to itself restores
        // normal behavior even when PIV initialization fails or unwinds.
        struct ResetVersion;
        impl Drop for ResetVersion {
            fn drop(&mut self) {
                set_override_version(DEV_VERSION);
            }
        }
        let _reset = ResetVersion;
        set_override_version(version);
        session = PivSession::new(management.into_connection()).map_err(|(err, _)| err)?;
        ensure!(session.version() == version, PivFailure::Changed);
    }
    ensure!(
        session.version() >= Version(5, 3, 0),
        "PIV slot metadata requires firmware 5.3 or later"
    );
    Ok(session)
}
impl YubiKeyPiv {
    /// Only call after the owner has opted in to repurposing retired key management slots.
    /// None selects the PIN-protected management key, never the factory default.
    pub fn create_in_retired_slot(
        &self,
        curve: PivCurve,
        management: Option<&ManagementKey>,
    ) -> Result<PivKey> {
        self.create(
            curve,
            management,
            |_| anyhow::bail!(PivFailure::Management),
            || Ok(()),
        )
    }
    pub(crate) fn create(
        &self,
        curve: PivCurve,
        management: Option<&ManagementKey>,
        manual: impl FnOnce(yubikit::piv::ManagementKeyType) -> Result<ManagementKey>,
        before_write: impl FnOnce() -> Result<()>,
    ) -> Result<PivKey> {
        let mut session = self.session()?;
        let pin = (self.pin)()?;
        session.verify_pin(&pin)?;
        match management {
            Some(key) => session.authenticate(key)?,
            None => {
                let entries = Zeroizing::new(piv_util::get_pivman_protected_data(&mut session)?);
                let key = if let Some((_, bytes)) = entries
                    .iter()
                    .find(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
                {
                    ManagementKey::new(session.management_key_type(), bytes)?
                } else {
                    manual(session.management_key_type())?
                };
                session.authenticate(&key).context(PivFailure::Management)?;
            }
        }
        let slot = empty_slot(&mut session).context(PivFailure::NoSlot)?;
        before_write()?;
        let (kind, hash) = curve.parameters();
        let generated = session
            .generate_key(slot, kind, PinPolicy::Always, TouchPolicy::Always)
            .context(PivFailure::Uncertain(slot as u8))?;
        // Never delete or retry generation after an ambiguous failure.
        let mut finish = || -> Result<PivKey> {
            let spki = generated.to_spki()?;
            let builder = RecoveryCertificate::builder(&spki)?;
            session.verify_pin(&pin)?;
            let signer = PivSigner::new(&mut session, slot, kind, hash, &spki);
            let cert = builder.build::<_, PivSignature>(&signer)?.to_der()?;
            let key = slot_key(&mut session, slot, &spki)?;
            RecoveryCertificate::verify(&key, &spki, &cert)?;
            session.put_certificate(slot, &cert, false)?;
            recover(&mut session, slot)
        };
        finish().context(PivFailure::Incomplete(slot as u8))
    }

    /// No PIN or management key is required to enumerate public discovery records.
    pub fn discover(&self) -> Result<Vec<PivKey>> {
        let mut session = self.session()?;
        let mut keys = vec![];
        for slot in retired_slots() {
            match recover(&mut session, slot) {
                Ok(key) => keys.push(key),
                Err(error) => {
                    if let Some(PivError::Connection(err)) = error.downcast_ref::<PivError>()
                        && !matches!(err, SmartCardError::Apdu { sw, .. } if matches!(Sw::from_u16(*sw), Some(Sw::FileNotFound | Sw::ReferenceDataNotFound)))
                    {
                        return Err(error);
                    }
                }
            }
        }
        Ok(keys)
    }

    pub(crate) fn sign_message(&self, key: &PivKey, message: &[u8]) -> Result<Vec<u8>> {
        let mut session = self.session()?;
        let slot = Slot::from_u8(key.slot()).context("invalid PIV slot")?;
        ensure!(
            &recover(&mut session, slot)? == key,
            "unexpected key in PIV slot"
        );
        let (kind, digest) = match key.public_key().len() {
            65 => (KeyType::EccP256, Sha256::digest(message).to_vec()),
            97 => (KeyType::EccP384, Sha384::digest(message).to_vec()),
            _ => anyhow::bail!("unsupported key"),
        };
        session.verify_pin(&(self.pin)()?)?;
        Ok(session.sign(slot, kind, &digest)?)
    }
}
impl PivService for YubiKeyPiv {
    fn sign(
        &self,
        key: &PivKey,
        message: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        self.sign_message(key, message).map_err(Into::into)
    }
}

fn retired_slots() -> impl Iterator<Item = Slot> {
    PivKey::RETIRED_SLOTS.filter_map(Slot::from_u8)
}

fn empty_slot(session: &mut PivSession<impl SmartCardConnection>) -> Option<Slot> {
    retired_slots().find(|&slot| {
        absent(session.get_slot_metadata(slot), Sw::ReferenceDataNotFound)
            && absent(
                session.get_object(ObjectId::from_slot(slot)),
                Sw::FileNotFound,
            )
    })
}

fn absent<T>(result: Result<T, PivError>, expected: Sw) -> bool {
    matches!(result, Err(PivError::Connection(SmartCardError::Apdu { sw, data })) if sw == expected as u16 && data.is_empty())
}

fn slot_key(session: &mut Session, slot: Slot, spki: &[u8]) -> Result<PivKey> {
    let metadata = session.get_slot_metadata(slot)?;
    ensure!(
        metadata.generated
            && metadata.pin_policy == PinPolicy::Always
            && metadata.touch_policy == TouchPolicy::Always,
        "unexpected PIV key policy"
    );
    ensure!(
        matches!(metadata.key_type, KeyType::EccP256 | KeyType::EccP384)
            && metadata.public_key.to_spki()? == spki,
        "unexpected PIV key"
    );
    let info = SubjectPublicKeyInfo::from_der(spki)?;
    PivKey::new(slot as u8, info.subject_public_key.raw_bytes().to_vec())
        .map_err(anyhow::Error::msg)
}

fn recover(session: &mut Session, slot: Slot) -> Result<PivKey> {
    let cert = session.get_certificate(slot)?;
    let spki = x509_cert::Certificate::from_der(&cert)?
        .tbs_certificate()
        .subject_public_key_info()
        .to_der()?;
    let key = slot_key(session, slot, &spki)?;
    RecoveryCertificate::verify(&key, &spki, &cert)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[derive(Debug)]
    struct Card {
        allow_empty: bool,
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
        group "YubiKeyPiv::reader_serial" {
            case "Development devices report a placeholder PIV version" {
                verify "resolve each card independently and reset the override after success and failure" {
                    let mut session = open_session(DevelopmentCard::new([6, 0, 0])).unwrap();
                    assert_eq!(session.version(), Version(6, 0, 0));
                    assert_eq!(session.get_serial().unwrap(), 42);
                    assert!(open_session(DevelopmentCard::new([5, 2, 9])).is_err());
                    let mut card = DevelopmentCard::new([6, 0, 0]);
                    card.fail_metadata = true;
                    assert!(open_session(card).is_err());
                    assert!(open_session(DevelopmentCard::new([0, 0, 1])).is_err());
                    let second = open_session(DevelopmentCard::new([5, 7, 2])).unwrap();
                    assert_eq!(second.version(), Version(5, 7, 2));
                    let production = open_session(Card { allow_empty: true }).unwrap();
                    assert_eq!(production.version(), Version(5, 7, 2));
                }
            }
        }
        group "empty_slot" {
            case "Skips unreadable slots and orphaned certificates" {
                verify "require both absence responses before selecting a retired slot" {
                    let mut session = PivSession::new(Card { allow_empty: true }).unwrap();
                    assert_eq!(empty_slot(&mut session), Some(Slot::Retired4));
                    let mut session = PivSession::new(Card { allow_empty: false }).unwrap();
                    assert_eq!(empty_slot(&mut session), None);
                    assert_eq!(retired_slots().count(), 20);
                }
            }
        }
    }
}
