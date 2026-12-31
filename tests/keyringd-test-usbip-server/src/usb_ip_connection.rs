use crate::{Session, export::Export, transfer::Transfer};
use anyhow::{Result, ensure};
use std::time::Duration;
use tokio::{
    io::AsyncWriteExt,
    net::{TcpStream, tcp::OwnedWriteHalf},
};

/// One host import owns a device session and its outstanding transfers.
pub(super) struct UsbIpConnection<'a> {
    export: &'a Export,
    session: Box<dyn Session>,
    pending: Vec<Transfer>,
}

impl<'a> UsbIpConnection<'a> {
    pub(super) fn new(export: &'a Export) -> Self {
        Self {
            export,
            session: export.device.open(),
            pending: Vec::new(),
        }
    }

    pub(super) async fn run(mut self, socket: TcpStream) -> Result<()> {
        let (mut input, mut output) = socket.into_split();
        // Keep the read future alive across polls, including partial TCP frames.
        let mut next = Box::pin(Transfer::read(&mut input));
        loop {
            tokio::select! {
                frame = &mut next => {
                    let (transfer, unlink) = frame?;
                    drop(next);
                    next = Box::pin(Transfer::read(&mut input));
                    if let Some(target) = unlink {
                        let status = if let Some(index) = self.pending.iter().position(|t| t.seq == target) {
                            self.pending.remove(index);
                            -104 // ECONNRESET
                        } else { 0 };
                        output.write_all(&transfer.reply(4, status, &[])).await?;
                    } else {
                        ensure!(self.pending.len() < 256, "too many outstanding transfers");
                        self.pending.push(transfer);
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(10)), if !self.pending.is_empty() => {}
            }

            self.flush_pending(&mut output).await?;
        }
    }

    async fn flush_pending(&mut self, output: &mut OwnedWriteHalf) -> Result<()> {
        let mut blocked = [false; 256];
        let mut index = 0;
        while index < self.pending.len() {
            let t = &self.pending[index];
            if blocked[t.ep as usize] {
                index += 1;
                continue;
            }
            let reply = match t.execute(self.export, self.session.as_mut()) {
                Ok(None) => {
                    blocked[t.ep as usize] = true;
                    index += 1;
                    continue;
                }
                Ok(Some(data)) => t.reply(3, 0, &data),
                _ => t.reply(3, -32, &[]), // EPIPE
            };
            self.pending.remove(index);
            output.write_all(&reply).await?;
        }

        Ok(())
    }
}
