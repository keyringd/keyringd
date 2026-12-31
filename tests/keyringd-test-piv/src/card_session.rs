use crate::card::{Card, DENIED, INVALID};
use aes::{
    Aes192,
    cipher::{BlockCipherEncrypt, KeyInit},
};
use std::sync::{Arc, Mutex};
use yubikit::{
    __internal::tlv::{parse_tlv_dict, tlv_encode, tlv_unpack},
    core::{Connection, Transport},
    smartcard::{SmartCardConnection, SmartCardError},
};

/// Authentication and command chaining last only for the current card session.
pub struct CardSession {
    card: Arc<Mutex<Card>>,
    verified: bool,
    admin: bool,
    witness: Option<[u8; 16]>,
    put_data: Vec<u8>,
}

impl CardSession {
    pub fn new(card: Arc<Mutex<Card>>) -> Self {
        Self {
            card,
            verified: false,
            admin: false,
            witness: None,
            put_data: Vec::new(),
        }
    }

    pub(super) fn transmit(&mut self, apdu: &[u8]) -> (Vec<u8>, u16) {
        match self.execute(apdu) {
            Ok(bytes) => (bytes, 0x9000),
            Err(status) => (vec![], status),
        }
    }

    fn reset_session(&mut self) {
        self.verified = false;
        self.admin = false;
        self.witness = None;
        self.put_data.clear();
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
            (0xf8, _) => Ok(self.card.lock().unwrap().serial().to_be_bytes().to_vec()),
            (0xf7, _) => self.card.lock().unwrap().metadata(id),
            (0x20, 0x80) => {
                if data.is_empty() && self.verified {
                    return Ok(vec![]);
                }
                self.verified = false;
                self.card.lock().unwrap().verify_pin(data)?;
                self.verified = true;
                Ok(vec![])
            }
            (0x24, 0x80 | 0x81) => self.card.lock().unwrap().change_pin_or_puk(id, data),
            (0x87, 0x9b) => self.authenticate(data),
            (0xff, 0xff) if self.admin && data.len() == 27 && data[..3] == [10, 0x9b, 24] => {
                self.card.lock().unwrap().set_management_key(&data[3..]);
                Ok(vec![])
            }
            (0xcb | 0xdb, _) => {
                let fields = parse_tlv_dict(data).map_err(|_| INVALID)?;
                let tag = fields.get(&0x5c).ok_or(INVALID)?;
                if *ins == 0xdb {
                    if !self.admin {
                        return Err(DENIED);
                    }

                    self.card
                        .lock()
                        .unwrap()
                        .write_object(tag, fields.get(&0x53).ok_or(INVALID)?);
                    Ok(vec![])
                } else {
                    let card = self.card.lock().unwrap();
                    let value = card.read_object(tag)?;
                    if tag == &[0x5f, 0xc1, 9] && !self.verified {
                        return Err(DENIED);
                    }
                    Ok(tlv_encode(0x53, value))
                }
            }
            (0x47, 0x82..=0x95) if self.admin => self.card.lock().unwrap().generate_key(id, data),
            (0x87, 0x82..=0x95) => {
                if !std::mem::take(&mut self.verified) {
                    return Err(DENIED);
                }
                self.card.lock().unwrap().sign(id, *param, data)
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
        Aes192::new_from_slice(self.card.lock().unwrap().management_key())
            .map_err(|_| INVALID)?
            .encrypt_block(&mut block);
        Ok(tlv_encode(0x7c, &tlv_encode(tag, &block)))
    }
}
impl Connection for CardSession {
    type Error = SmartCardError;
    fn close(&mut self) {
        self.reset_session()
    }
}
impl SmartCardConnection for CardSession {
    fn transport(&self) -> Transport {
        Transport::Usb
    }
    fn send_and_receive(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), SmartCardError> {
        Ok(self.transmit(apdu))
    }
}
