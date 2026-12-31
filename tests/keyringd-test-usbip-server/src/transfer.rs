use anyhow::{Result, ensure};
use tokio::io::AsyncReadExt;

pub(crate) struct Transfer {
    pub(super) seq: u32,
    pub(super) ep: u8,
    setup: [u8; 8],
    length: usize,
    data: Vec<u8>,
}

impl Transfer {
    pub(super) async fn read(
        input: &mut tokio::net::tcp::OwnedReadHalf,
    ) -> Result<(Self, Option<u32>)> {
        let mut header = [0; 48];
        input.read_exact(&mut header).await?;
        let word = |i: usize| u32::from_be_bytes(header[i..i + 4].try_into().unwrap());
        ensure!(matches!(word(0), 1 | 2) && word(12) <= 1 && word(16) < 16);
        let unlink = (word(0) == 2).then(|| word(20));
        let length = if unlink.is_some() {
            0
        } else {
            word(24) as usize
        };
        // libccid posts 65,556-byte IN buffers. Only OUT allocates a payload here.
        ensure!(word(12) == 1 || length <= 65536);
        let ep = (word(16) | word(12) << 7) as u8;
        let mut data = vec![0; if ep & 128 == 0 { length } else { 0 }];
        input.read_exact(&mut data).await?;
        Ok((
            Self {
                seq: word(4),
                ep,
                setup: header[40..].try_into().unwrap(),
                length,
                data,
            },
            unlink,
        ))
    }

    pub(super) fn execute(
        &self,
        export: &crate::export::Export,
        session: &mut dyn crate::Session,
    ) -> Result<Option<Vec<u8>>> {
        let response = if self.ep & 127 == 0 && self.setup[0] & 0x60 == 0 {
            Some(export.control(self.setup)?)
        } else {
            session.transfer(self.ep, self.setup, &self.data, self.length)?
        };
        ensure!(
            response
                .as_ref()
                .is_none_or(|data| data.len() <= self.length),
            "oversized USB response"
        );
        Ok(response)
    }

    pub(super) fn reply(&self, kind: u32, status: i32, data: &[u8]) -> Vec<u8> {
        let mut reply = vec![0; 48];
        reply[..4].copy_from_slice(&kind.to_be_bytes());
        reply[4..8].copy_from_slice(&self.seq.to_be_bytes());
        reply[20..24].copy_from_slice(&status.to_be_bytes());
        if kind == 3 && status == 0 {
            let size = if self.ep & 128 != 0 {
                reply.extend_from_slice(data);
                data.len()
            } else {
                self.length
            };
            reply[24..28].copy_from_slice(&(size as u32).to_be_bytes());
        }
        reply
    }
}
