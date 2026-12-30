use crate::Card;
use anyhow::{Result, ensure};
use keyringd_test_usbip_server::Session;
use std::sync::{Arc, Mutex};

pub(crate) struct Ccid {
    card: Arc<Mutex<Card>>,
    pending: Vec<u8>,
    input: Vec<u8>,
    powered: bool,
}

impl Ccid {
    pub fn new(card: Arc<Mutex<Card>>) -> Self {
        Self {
            card,
            pending: vec![],
            input: vec![],
            powered: false,
        }
    }
    fn process(&mut self) -> Result<()> {
        if self.input.len() < 10 {
            return Ok(());
        }
        let length = u32::from_le_bytes(self.input[1..5].try_into()?) as usize;
        ensure!(length <= 8182);
        if self.input.len() < 10 + length {
            return Ok(());
        }
        let request = std::mem::take(&mut self.input);
        ensure!(request.len() == 10 + length && self.pending.is_empty());
        let mut data = vec![];
        let mut specific = 0;
        let mut error = 0;
        let mut failed = false;
        let mut card = self.card.lock().unwrap();
        let kind = match request[0] {
            0x62 => {
                // Power on, T=1 ATR
                self.powered = true;
                card.reset_session();
                data.extend([0x3b, 0x80, 1, 0x81]);
                0x80
            }
            0x63 => {
                self.powered = false;
                card.reset_session();
                specific = 1;
                0x81
            }
            0x65 => 0x81,
            0x61 | 0x6c | 0x6d => {
                specific = 1;
                data.extend([0x11, 0x10, 0, 0x4d, 0, 0xfe, 0]);
                0x82
            }
            0x6f if self.powered => {
                let (out, status) = card.transmit(&request[10..]);
                data = out;
                data.extend(status.to_be_bytes());
                0x80
            }
            _ => {
                failed = true;
                error = if self.powered { 0 } else { 0xfe };
                0x81
            }
        };
        self.pending.push(kind);
        self.pending.extend((data.len() as u32).to_le_bytes());
        let status = u8::from(!self.powered) | if failed { 0x40 } else { 0 };
        self.pending
            .extend([request[5], request[6], status, error, specific]);
        self.pending.extend(data);
        Ok(())
    }
}

impl Session for Ccid {
    fn transfer(&mut self, ep: u8, _: [u8; 8], data: &[u8], len: usize) -> Result<Option<Vec<u8>>> {
        match ep {
            1 => {
                self.input.extend_from_slice(data);
                self.process()?;
                Ok(Some(vec![]))
            }
            0x81 if self.pending.is_empty() => Ok(None),
            0x81 => Ok(Some(
                self.pending.drain(..len.min(self.pending.len())).collect(),
            )),
            _ => anyhow::bail!("unsupported CCID request"),
        }
    }
}
