use crate::{Card, ccid::Ccid};
use keyringd_test_usbip_server::{Device, Session};
use std::sync::{Arc, Mutex};

/// One permanently inserted T=1 card. The test fixture grants touch automatically.
pub struct VirtualYubiKey {
    serial: u32,
    card: Arc<Mutex<Card>>,
}
impl VirtualYubiKey {
    pub fn new(serial: u32) -> Self {
        Self {
            serial,
            card: Arc::new(Mutex::new(Card::new(serial))),
        }
    }
}
impl Device for VirtualYubiKey {
    fn descriptor(&self) -> [u8; 18] {
        // CCID-only test device matched by libccid's Yubico reader entry.
        [18, 1, 0, 2, 0, 0, 0, 64, 0x50, 0x10, 4, 4, 0, 5, 1, 2, 3, 1]
    }
    fn strings(&self) -> Vec<String> {
        vec![
            "Yubico".into(),
            "YubiKey CCID".into(),
            self.serial.to_string(),
        ]
    }
    fn configuration(&self) -> Vec<u8> {
        // Configuration, one CCID interface, functional descriptor, two bulk pipes.
        let mut bytes = vec![9, 2, 86, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, 2, 0x0b, 0, 0, 0];
        bytes.extend([54, 0x21, 0x10, 1, 0, 7]);
        for field in [2u32, 4000, 4000] {
            bytes.extend(field.to_le_bytes());
        }
        bytes.push(0);
        for rate in [307200u32, 307200] {
            bytes.extend(rate.to_le_bytes());
        }
        bytes.push(0);
        // IFSD, synchronous protocols, mechanical, automatic parameters and extended APDUs, maximum frame.
        for field in [254u32, 0, 0, 0x0004087e, 8192] {
            bytes.extend(field.to_le_bytes());
        }
        bytes.extend([0, 0, 0, 0, 0, 1]);
        for address in [1, 0x81] {
            bytes.extend([7, 5, address, 2, 64, 0, 0]);
        }
        bytes
    }
    fn open(&self) -> Box<dyn Session> {
        Box::new(Ccid::new(self.card.clone()))
    }
}
