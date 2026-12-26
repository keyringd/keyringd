use crate::Device;
use std::sync::Arc;

pub(crate) struct Export {
    pub device: Arc<dyn Device>,
    pub number: u16,
    pub claimed: std::sync::atomic::AtomicBool,
    pub removed: tokio::sync::watch::Sender<bool>,
}

impl Export {
    pub fn bus_id(&self) -> String {
        format!("1-{}", self.number)
    }

    pub fn record(&self, list: bool) -> Vec<u8> {
        let mut record = vec![0; 312];
        let id = self.bus_id();
        let path = format!("/sys/devices/virtual/usbip/{id}");
        record[..path.len()].copy_from_slice(path.as_bytes());
        record[256..256 + id.len()].copy_from_slice(id.as_bytes());
        record[288..292].copy_from_slice(&1u32.to_be_bytes());
        record[292..296].copy_from_slice(&u32::from(self.number).to_be_bytes());
        record[296..300].copy_from_slice(&2u32.to_be_bytes());
        let d = self.device.descriptor();
        for i in [0, 2, 4] {
            record[300 + i..302 + i].copy_from_slice(&[d[9 + i], d[8 + i]]);
        }
        record[306..309].copy_from_slice(&d[4..7]);
        let config = self.device.configuration();
        record[309..].copy_from_slice(&[config[5], 1, config[4]]);
        if list {
            let mut rest = &config[..];
            while rest.len() >= 2 && rest[0] >= 2 && rest[0] as usize <= rest.len() {
                if rest[1] == 4 && rest[0] >= 9 && rest[3] == 0 {
                    record.extend_from_slice(&rest[5..8]);
                    record.push(0);
                }
                rest = &rest[rest[0] as usize..];
            }
        }
        record
    }

    pub fn control(&self, setup: [u8; 8]) -> anyhow::Result<Vec<u8>> {
        let mut bytes = match (setup[0], setup[1]) {
            (0x80, 6) => match (setup[3], setup[2]) {
                (1, _) => self.device.descriptor().to_vec(),
                (2, _) => self.device.configuration(),
                (3, 0) => vec![4, 3, 9, 4],
                (3, n) => {
                    let strings = self.device.strings();
                    let string = strings
                        .get(n as usize - 1)
                        .ok_or_else(|| anyhow::anyhow!("missing string"))?;
                    let mut data = vec![0, 3];
                    data.extend(string.encode_utf16().take(126).flat_map(u16::to_le_bytes));
                    data[0] = data.len() as u8;
                    data
                }
                _ => anyhow::bail!("unknown descriptor"),
            },
            (0x80..=0x82, 0) => vec![0, 0],
            (0x80, 8) => vec![1],
            (0x81, 10) => vec![0],
            (0, 5 | 9) | (1, 11) | (2, 1) => vec![],
            _ => anyhow::bail!("unsupported standard request"),
        };
        bytes.truncate(u16::from_le_bytes([setup[6], setup[7]]) as usize);
        Ok(bytes)
    }
}
