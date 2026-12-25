use super::{PivAccessControl, PivAccessSettings};
use crate::{PivError, PivPin};
use aes::{
    Aes192,
    cipher::{BlockCipherEncrypt, KeyInit},
};
use tokio_util::sync::CancellationToken;
use yubikit::{
    __internal::tlv::tlv_encode,
    core::{Connection, Transport},
    piv::{DEFAULT_MANAGEMENT_KEY, PivSession},
    smartcard::{SmartCardConnection, SmartCardError},
};

/// Exercise real YubiKit command encoding and management authentication in memory.
#[derive(Debug)]
struct Card {
    pin: [u8; 8],
    puk: [u8; 8],
    management: Vec<u8>,
    admin: Vec<u8>,
    printed: Vec<u8>,
    writes: Vec<u8>,
    fail_at: Option<usize>,
    corrupt_readback: bool,
    cancel_during_preparation: Option<CancellationToken>,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            pin: *b"123456\xff\xff",
            puk: *b"12345678",
            management: DEFAULT_MANAGEMENT_KEY.to_vec(),
            admin: vec![],
            printed: vec![],
            writes: vec![],
            fail_at: None,
            corrupt_readback: false,
            cancel_during_preparation: None,
        }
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
        let ins = apdu[1];
        let id = apdu[3];
        let data = match apdu {
            [_, _, _, _, 0, hi, lo, rest @ ..] => {
                &rest[..usize::from(u16::from_be_bytes([*hi, *lo]))]
            }
            [_, _, _, _, len, rest @ ..] => &rest[..usize::from(*len)],
            _ => &[],
        };
        if matches!(ins, 0x24 | 0xdb | 0xff) {
            self.writes.push(ins);
            if self.fail_at == Some(self.writes.len()) {
                return Ok((vec![], 0x6982));
            }
        }
        let out = match (ins, id) {
            (0xa4, _) => vec![],
            (0xfd, _) => vec![5, 7, 2],
            (0xf8, _) => 42u32.to_be_bytes().to_vec(),
            (0xf7, 0x9b) => vec![
                1,
                1,
                10,
                2,
                2,
                0,
                1,
                5,
                1,
                u8::from(self.management == DEFAULT_MANAGEMENT_KEY),
            ],
            (0xf7, 0x80 | 0x81) => {
                let default = if id == 0x80 {
                    self.pin == Card::default().pin
                } else {
                    self.puk == Card::default().puk
                };
                vec![5, 1, u8::from(default), 6, 2, 3, 2]
            }
            (0x20, 0x80) => {
                assert_eq!(data, self.pin);
                vec![]
            }
            (0x24, 0x80 | 0x81) => {
                let credential = if id == 0x80 {
                    &mut self.pin
                } else {
                    &mut self.puk
                };
                assert_eq!(&data[..8], credential);
                credential.copy_from_slice(&data[8..]);
                vec![]
            }
            (0x87, 0x9b) => {
                let witness = data.len() == 4;
                let mut block = aes::Block::default();
                if !witness {
                    assert_eq!(&data[4..20], &[0; 16]);
                    block.copy_from_slice(&data[22..]);
                }
                Aes192::new_from_slice(&self.management)
                    .unwrap()
                    .encrypt_block(&mut block);
                tlv_encode(0x7c, &tlv_encode(if witness { 0x80 } else { 0x82 }, &block))
            }
            (0xcb | 0xdb, _) => {
                if ins == 0xcb
                    && let Some(token) = self.cancel_during_preparation.take()
                {
                    token.cancel();
                }
                let object = match data[2..5] {
                    [0x5f, 0xff, 0] => &mut self.admin,
                    [0x5f, 0xc1, 9] => &mut self.printed,
                    _ => panic!("unexpected PIV data object"),
                };
                if ins == 0xdb {
                    *object = data[7..].to_vec();
                    if self.corrupt_readback {
                        object.fill(0);
                    }
                    vec![]
                } else if object.is_empty() {
                    return Ok((vec![], 0x6a82));
                } else {
                    tlv_encode(0x53, object)
                }
            }
            (0xff, 0xff) => {
                assert_eq!(&data[..3], &[10, 0x9b, 24]);
                assert_eq!(&data[3..], &self.printed[4..]);
                self.management = data[3..].to_vec();
                vec![]
            }
            _ => panic!("unexpected command {ins} {id}"),
        };
        Ok((out, 0x9000))
    }
}

keyringd_testkit::scenario! {
    group "PIV initial setup" {
        case "Setup requires all factory defaults" {
            verify "check all eight combinations without writing to partially configured cards" {
                for mask in 0..8 {
                    let mut card = Card::default();
                    if mask & 1 != 0 { card.pin = *b"78889999"; }
                    if mask & 2 != 0 { card.puk = *b"56789999"; }
                    if mask & 4 != 0 { card.management = vec![0x11; 24]; }
                    let mut session = PivSession::new(card).unwrap();
                    let settings = PivAccessSettings::read(&mut session).unwrap();
                    assert_eq!(settings.has_all_factory_defaults(), mask == 0);
                    assert_eq!(settings.has_any_factory_default(), mask != 7);
                    let mut access = PivAccessControl::new(&mut session);
                    if mask != 0 {
                        let result = access.set_up_access_control(42, &settings, &PivPin::new("74561122").unwrap(), &CancellationToken::new());
                        assert!(matches!(result, Err(PivError::SettingsChanged)));
                    }
                    let pin = if mask & 1 == 0 { "123456" } else { "78889999" };
                    let result = access.authenticate_for_key_creation(42, &settings, &PivPin::new(pin).unwrap());
                    assert_eq!(result.is_ok(), mask != 0 && mask & 4 == 0);
                    if mask & 4 != 0 {
                        assert!(matches!(result, Err(PivError::PinProtectionRequired)));
                    }
                    assert!(session.into_connection().writes.is_empty());
                }
            }
        }
        case "PIN-protected provisioning" {
            verify "set both codes and reload the random key on a later session" {
                let mut session = PivSession::new(Card::default()).unwrap();
                let settings = PivAccessSettings::read(&mut session).unwrap();
                let pin = PivPin::new("74561122").unwrap();
                PivAccessControl::new(&mut session).set_up_access_control(42, &settings, &pin, &CancellationToken::new()).unwrap();
                let card = session.into_connection();
                assert_eq!(card.pin, *b"74561122");
                assert_eq!(card.puk, card.pin);
                assert_ne!(card.management, DEFAULT_MANAGEMENT_KEY);
                assert_eq!(card.writes, [0x24,0x24,0xdb,0xff,0xdb]);
                let mut session = PivSession::new(card).unwrap();
                let settings = PivAccessSettings::read(&mut session).unwrap();
                PivAccessControl::new(&mut session).authenticate_for_key_creation(42, &settings, &pin).unwrap();
                assert_eq!(session.into_connection().writes.len(), 5);
            }
        }
        case "The device and consent must still match before changing credentials" {
            verify "reject a different serial or cancellation before the first write" {
                for (serial, cancel) in [(7, false), (42, true)] {
                    let cancellation = CancellationToken::new();
                    let card = Card { cancel_during_preparation: cancel.then(|| cancellation.clone()), ..Card::default() };
                    let mut session = PivSession::new(card).unwrap();
                    let settings = PivAccessSettings::read(&mut session).unwrap();
                    let pin = PivPin::new("567891").unwrap();
                    let result = PivAccessControl::new(&mut session).set_up_access_control(serial, &settings, &pin, &cancellation);
                    if cancel {
                        assert!(matches!(result, Err(PivError::Cancelled)));
                    } else {
                        assert!(matches!(result, Err(PivError::SettingsChanged)));
                    }
                    assert!(session.into_connection().writes.is_empty());
                }
            }
        }
        case "Interrupted setup" {
            verify "fail closed at every write and retain the active management key" {
                let pin = PivPin::new("74561122").unwrap();
                let cancellation = CancellationToken::new();
                for fail_at in 1..=5 {
                    let mut session = PivSession::new(Card { fail_at: Some(fail_at), ..Default::default() }).unwrap();
                    let settings = PivAccessSettings::read(&mut session).unwrap();
                    let error = PivAccessControl::new(&mut session).set_up_access_control(42, &settings, &pin, &cancellation).unwrap_err();
                    assert!(std::error::Error::source(&error).is_some());
                    let card = session.into_connection();
                    assert_eq!(card.writes.len(), fail_at);
                    assert!(card.management == DEFAULT_MANAGEMENT_KEY || card.management == card.printed[4..]);
                }
                let mut session = PivSession::new(Card { corrupt_readback: true, ..Default::default() }).unwrap();
                let settings = PivAccessSettings::read(&mut session).unwrap();
                assert!(PivAccessControl::new(&mut session).set_up_access_control(42, &settings, &pin, &cancellation).is_err());
                assert_eq!(session.into_connection().management, DEFAULT_MANAGEMENT_KEY);
            }
        }
    }
}
