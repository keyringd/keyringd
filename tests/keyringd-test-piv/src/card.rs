use crate::slot_key::SlotKey;
use aes::{
    Aes192,
    cipher::{BlockCipherEncrypt, KeyInit},
};
use std::collections::HashMap;
use yubikit::{
    __internal::tlv::{parse_tlv_dict, tlv_encode, tlv_unpack},
    core::{Connection, Transport},
    piv::DEFAULT_MANAGEMENT_KEY,
    smartcard::{SmartCardConnection, SmartCardError},
};

const INVALID: u16 = 0x6a80;
const DENIED: u16 = 0x6982;
const MISSING: u16 = 0x6a88;
const PIN: [u8; 8] = *b"123456\xff\xff";
const PUK: [u8; 8] = *b"12345678";

pub struct Card {
    serial: u32,
    pin: [u8; 8],
    puk: [u8; 8],
    management: Vec<u8>,
    objects: HashMap<Vec<u8>, Vec<u8>>,
    slots: HashMap<u8, SlotKey>,
    retries: u8,
    verified: bool,
    admin: bool,
    witness: Option<[u8; 16]>,
    put_data: Vec<u8>,
}

impl Card {
    pub fn new(serial: u32) -> Self {
        Self {
            serial,
            pin: PIN,
            puk: PUK,
            management: DEFAULT_MANAGEMENT_KEY.to_vec(),
            objects: HashMap::new(),
            slots: HashMap::new(),
            retries: 3,
            verified: false,
            admin: false,
            witness: None,
            put_data: Vec::new(),
        }
    }
    pub fn reset_session(&mut self) {
        self.verified = false;
        self.admin = false;
        self.witness = None;
        self.put_data.clear();
    }
    pub fn transmit(&mut self, apdu: &[u8]) -> (Vec<u8>, u16) {
        match self.execute(apdu) {
            Ok(bytes) => (bytes, 0x9000),
            Err(status) => (vec![], status),
        }
    }

    fn execute(&mut self, apdu: &[u8]) -> Result<Vec<u8>, u16> {
        let [cla, ins, param, id, rest @ ..] = apdu else {
            return Err(INVALID);
        };
        let data = match rest {
            [] | [_] => &[][..],
            [0, hi, lo, tail @ ..] => tail
                .get(..u16::from_be_bytes([*hi, *lo]) as usize)
                .ok_or(INVALID)?,
            [len, tail @ ..] => tail.get(..*len as usize).ok_or(INVALID)?,
        };
        // PC/SC can split certificate writes into chained short APDUs.
        let mut chained = std::mem::take(&mut self.put_data);
        let data = if *ins == 0xdb && (*cla & 0x10 != 0 || !chained.is_empty()) {
            if !self.admin || chained.len() + data.len() > 8192 {
                return Err(DENIED);
            }
            chained.extend_from_slice(data);
            if *cla & 0x10 != 0 {
                self.put_data = chained;
                return Ok(vec![]);
            }
            &chained[..]
        } else {
            data
        };
        let id = *id;
        match (*ins, id) {
            (0xa4, _) => {
                self.reset_session();
                Ok(vec![])
            }
            (0xfd, _) => Ok(vec![5, 7, 2]),
            (0xf8, _) => Ok(self.serial.to_be_bytes().to_vec()),
            (0xf7, 0x80 | 0x81) => {
                let (default, left) = if id == 0x80 {
                    (self.pin == PIN, self.retries)
                } else {
                    (self.puk == PUK, 3)
                };
                Ok(vec![5, 1, default.into(), 6, 2, 3, left])
            }
            (0xf7, 0x9b) => Ok(vec![
                1,
                1,
                10,
                2,
                2,
                0,
                1,
                5,
                1,
                (self.management == DEFAULT_MANAGEMENT_KEY).into(),
            ]),
            (0xf7, _) => {
                let key = self.slots.get(&id).ok_or(MISSING)?;
                let mut metadata = vec![1, 1, key.algorithm(), 2, 2, 3, 2, 3, 1, 1];
                metadata.extend(tlv_encode(4, &tlv_encode(0x86, &key.point())));
                Ok(metadata)
            }
            (0x20, 0x80) => {
                if self.retries == 0 {
                    return Err(0x6983);
                }
                if data.is_empty() && self.verified {
                    return Ok(vec![]);
                }
                self.verified = data == self.pin;
                if !self.verified {
                    if !data.is_empty() {
                        self.retries -= 1;
                    }
                    return Err(0x63c0 + self.retries as u16);
                }
                self.retries = 3;
                Ok(vec![])
            }
            (0x24, 0x80 | 0x81) => {
                let old = if id == 0x80 {
                    &mut self.pin
                } else {
                    &mut self.puk
                };
                if data.len() != 16 || data[..8] != *old {
                    return Err(DENIED);
                }
                old.copy_from_slice(&data[8..]);
                Ok(vec![])
            }
            (0x87, 0x9b) => self.authenticate(data),
            (0xff, 0xff) if self.admin && data.len() == 27 && data[..3] == [10, 0x9b, 24] => {
                self.management = data[3..].to_vec();
                Ok(vec![])
            }
            (0xcb | 0xdb, _) => {
                let fields = parse_tlv_dict(data).map_err(|_| INVALID)?;
                let tag = fields.get(&0x5c).ok_or(INVALID)?;
                if *ins == 0xdb {
                    if !self.admin {
                        return Err(DENIED);
                    }
                    self.objects
                        .insert(tag.clone(), fields.get(&0x53).ok_or(INVALID)?.clone());
                    Ok(vec![])
                } else {
                    let value = self.objects.get(tag).ok_or(0x6a82u16)?;
                    if tag == &[0x5f, 0xc1, 9] && !self.verified {
                        return Err(DENIED);
                    }
                    Ok(tlv_encode(0x53, value))
                }
            }
            (0x47, 0x82..=0x95) if self.admin => {
                let inner = tlv_unpack(0xac, data).map_err(|_| INVALID)?;
                let fields = parse_tlv_dict(&inner).map_err(|_| INVALID)?;
                if fields.get(&0xaa).map(Vec::as_slice) != Some(&[3])
                    || fields.get(&0xab).map(Vec::as_slice) != Some(&[2])
                    || self.slots.contains_key(&id)
                {
                    return Err(INVALID);
                }
                let algorithm = *fields.get(&0x80).and_then(|v| v.first()).ok_or(INVALID)?;
                let key = SlotKey::generate(algorithm).ok_or(INVALID)?;
                let result = tlv_encode(0x7f49, &tlv_encode(0x86, &key.point()));
                self.slots.insert(id, key);
                Ok(result)
            }
            (0x87, 0x82..=0x95) => {
                if !std::mem::take(&mut self.verified) {
                    return Err(DENIED);
                }
                let key = self.slots.get(&id).ok_or(MISSING)?;
                if *param != key.algorithm() {
                    return Err(INVALID);
                }
                let inner = tlv_unpack(0x7c, data).map_err(|_| INVALID)?;
                let fields = parse_tlv_dict(&inner).map_err(|_| INVALID)?;
                let signature = key.sign(fields.get(&0x81).ok_or(INVALID)?).ok_or(INVALID)?;
                Ok(tlv_encode(0x7c, &tlv_encode(0x82, &signature)))
            }
            _ => Err(0x6d00),
        }
    }
    fn authenticate(&mut self, data: &[u8]) -> Result<Vec<u8>, u16> {
        let inner = tlv_unpack(0x7c, data).map_err(|_| INVALID)?;
        let fields = parse_tlv_dict(&inner).map_err(|_| INVALID)?;
        let proof = fields.get(&0x80).ok_or(INVALID)?;
        let mut block = aes::Block::default();
        let tag = if proof.is_empty() {
            self.admin = false;
            let mut witness = [0; 16];
            getrandom::fill(&mut witness).map_err(|_| INVALID)?;
            self.witness = Some(witness);
            block.copy_from_slice(&witness);
            0x80
        } else {
            if self.witness.take().as_ref().map(|v| v.as_slice()) != Some(proof) {
                return Err(DENIED);
            }
            let challenge = fields.get(&0x81).filter(|v| v.len() == 16).ok_or(INVALID)?;
            block.copy_from_slice(challenge);
            self.admin = true;
            0x82
        };
        Aes192::new_from_slice(&self.management)
            .map_err(|_| INVALID)?
            .encrypt_block(&mut block);
        Ok(tlv_encode(0x7c, &tlv_encode(tag, &block)))
    }
}
impl Connection for Card {
    type Error = SmartCardError;
    fn close(&mut self) {
        self.reset_session()
    }
}
impl SmartCardConnection for Card {
    fn transport(&self) -> Transport {
        Transport::Usb
    }
    fn send_and_receive(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), SmartCardError> {
        Ok(self.transmit(apdu))
    }
}
