use crate::slot_key::SlotKey;
use std::collections::HashMap;
use yubikit::{
    __internal::tlv::{parse_tlv_dict, tlv_encode, tlv_unpack},
    piv::DEFAULT_MANAGEMENT_KEY,
};

pub(super) const INVALID: u16 = 0x6a80;
pub(super) const DENIED: u16 = 0x6982;
const MISSING: u16 = 0x6a88;
const PIN: [u8; 8] = *b"123456\xff\xff";
const PUK: [u8; 8] = *b"12345678";

/// State retained across power cycles and USB connections.
pub struct Card {
    serial: u32,
    pin: [u8; 8],
    puk: [u8; 8],
    management: Vec<u8>,
    objects: HashMap<Vec<u8>, Vec<u8>>,
    slots: HashMap<u8, SlotKey>,
    retries: u8,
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
        }
    }

    pub(super) fn serial(&self) -> u32 {
        self.serial
    }

    pub(super) fn management_key(&self) -> &[u8] {
        &self.management
    }

    pub(super) fn set_management_key(&mut self, key: &[u8]) {
        self.management = key.to_vec();
    }

    pub(super) fn metadata(&self, id: u8) -> Result<Vec<u8>, u16> {
        match id {
            0x80 | 0x81 => {
                let (default, left) = if id == 0x80 {
                    (self.pin == PIN, self.retries)
                } else {
                    (self.puk == PUK, 3)
                };
                Ok(vec![5, 1, default.into(), 6, 2, 3, left])
            }
            0x9b => Ok(vec![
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
            _ => {
                let key = self.slots.get(&id).ok_or(MISSING)?;
                let mut metadata = vec![1, 1, key.algorithm(), 2, 2, 3, 2, 3, 1, 1];
                metadata.extend(tlv_encode(4, &tlv_encode(0x86, &key.point())));
                Ok(metadata)
            }
        }
    }

    pub(super) fn verify_pin(&mut self, data: &[u8]) -> Result<(), u16> {
        if self.retries == 0 {
            return Err(0x6983);
        }
        if data != self.pin {
            if !data.is_empty() {
                self.retries -= 1;
            }
            return Err(0x63c0 + self.retries as u16);
        }
        self.retries = 3;
        Ok(())
    }

    pub(super) fn change_pin_or_puk(&mut self, id: u8, data: &[u8]) -> Result<Vec<u8>, u16> {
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

    pub(super) fn write_object(&mut self, tag: &[u8], value: &[u8]) {
        self.objects.insert(tag.to_vec(), value.to_vec());
    }

    pub(super) fn read_object(&self, tag: &[u8]) -> Result<&[u8], u16> {
        self.objects.get(tag).map(Vec::as_slice).ok_or(0x6a82)
    }

    pub(super) fn generate_key(&mut self, id: u8, data: &[u8]) -> Result<Vec<u8>, u16> {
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

    pub(super) fn sign(&self, id: u8, algorithm: u8, data: &[u8]) -> Result<Vec<u8>, u16> {
        let key = self.slots.get(&id).ok_or(MISSING)?;
        if algorithm != key.algorithm() {
            return Err(INVALID);
        }
        let inner = tlv_unpack(0x7c, data).map_err(|_| INVALID)?;
        let fields = parse_tlv_dict(&inner).map_err(|_| INVALID)?;
        let signature = key.sign(fields.get(&0x81).ok_or(INVALID)?).ok_or(INVALID)?;
        Ok(tlv_encode(0x7c, &tlv_encode(0x82, &signature)))
    }
}
