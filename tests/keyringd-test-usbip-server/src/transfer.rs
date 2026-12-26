use crate::export::Export;
use anyhow::{Result, ensure};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub(crate) struct Transfer {
    seq: u32,
    ep: u8,
    setup: [u8; 8],
    length: usize,
    data: Vec<u8>,
}

impl Transfer {
    pub async fn run(socket: TcpStream, device: &Export) -> Result<()> {
        let (mut input, mut output) = socket.into_split();
        let mut session = device.device.open();
        let mut pending: Vec<Self> = Vec::new();
        // Keep the read future alive across polls, including partial TCP frames.
        let mut next = Box::pin(Self::read(&mut input));
        loop {
            tokio::select! {
                frame = &mut next => {
                    let (transfer, unlink) = frame?;
                    drop(next);
                    next = Box::pin(Self::read(&mut input));
                    if let Some(target) = unlink {
                        let status = if let Some(index) = pending.iter().position(|t| t.seq == target) {
                            pending.remove(index);
                            -104 // ECONNRESET
                        } else { 0 };
                        output.write_all(&transfer.reply(4, status, &[])).await?;
                    } else {
                        ensure!(pending.len() < 256, "too many outstanding transfers");
                        pending.push(transfer);
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(10)), if !pending.is_empty() => {}
            }
            let mut blocked = [false; 256];
            let mut index = 0;
            while index < pending.len() {
                let t = &pending[index];
                if blocked[t.ep as usize] {
                    index += 1;
                    continue;
                }
                let result = if t.ep & 127 == 0 && t.setup[0] & 0x60 == 0 {
                    device.control(t.setup).map(Some)
                } else {
                    session.transfer(t.ep, t.setup, &t.data, t.length)
                };
                let reply = match result {
                    Ok(None) => {
                        blocked[t.ep as usize] = true;
                        index += 1;
                        continue;
                    }
                    Ok(Some(data)) if data.len() <= t.length => t.reply(3, 0, &data),
                    _ => t.reply(3, -32, &[]), // EPIPE
                };
                pending.remove(index);
                output.write_all(&reply).await?;
            }
        }
    }

    async fn read(input: &mut tokio::net::tcp::OwnedReadHalf) -> Result<(Self, Option<u32>)> {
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

    fn reply(&self, kind: u32, status: i32, data: &[u8]) -> Vec<u8> {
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
