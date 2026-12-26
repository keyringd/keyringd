use super::{connection::UsbIpConnection, protocol::management};
use anyhow::{Context, Result, ensure};
use std::{net::SocketAddr, time::Duration};
use tokio::runtime::Runtime;
use yubikit::{
    core::{Connection, Transport},
    smartcard::{SmartCardConnection, SmartCardError},
};

/// Userspace adapter for the virtual CCID reader on hosts without a USB/IP driver.
/// YubiKit calls it synchronously on a blocking worker.
pub struct UsbIpCcidConnection {
    usb: UsbIpConnection,
    runtime: Runtime,
    sequence: u8,
}

impl UsbIpCcidConnection {
    pub fn open(address: SocketAddr) -> Result<Self> {
        ensure!(address.ip().is_loopback(), "expected a local test reader");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let usb = runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let devices = management::enumerate(address, 0x0b).await?;
                let device = devices.first().context("no virtual CCID reader")?;
                let usb = UsbIpConnection::import(device).await?;
                usb.configure(1).await?;
                Ok::<_, anyhow::Error>(usb)
            })
            .await?
        })?;
        let mut reader = Self {
            usb,
            runtime,
            sequence: 0,
        };
        reader.exchange(0x62, &[])?;
        Ok(reader)
    }

    fn exchange(&mut self, command: u8, data: &[u8]) -> Result<Vec<u8>> {
        let seq = self.sequence;
        self.sequence = seq.wrapping_add(1);
        let mut frame = vec![command];
        frame.extend(u32::try_from(data.len())?.to_le_bytes());
        frame.extend([0, seq, 0, 0, 0]);
        frame.extend(data);
        let reply = self
            .runtime
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(5), async {
                    self.usb
                        .submit(false, 1, frame.len(), [0; 8], &frame, 0)
                        .await?;
                    self.usb.submit(true, 1, 8192, [0; 8], &[], 0).await
                })
                .await
            })??
            .data;
        ensure!(
            reply.len() >= 10 && reply[0] == 0x80 && reply[5..8] == [0, seq, 0],
            "invalid CCID data block"
        );
        ensure!(
            u32::from_le_bytes(reply[1..5].try_into()?) as usize == reply.len() - 10,
            "invalid CCID payload length"
        );
        Ok(reply[10..].to_vec())
    }
}

impl Connection for UsbIpCcidConnection {
    type Error = SmartCardError;
    fn close(&mut self) {}
}

impl SmartCardConnection for UsbIpCcidConnection {
    fn transport(&self) -> Transport {
        Transport::Usb
    }
    fn send_and_receive(&mut self, apdu: &[u8]) -> Result<(Vec<u8>, u16), SmartCardError> {
        let mut data = self
            .exchange(0x6f, apdu)
            .map_err(|e| SmartCardError::Transport(e.into()))?;
        let [.., hi, lo] = data.as_slice() else {
            return Err(SmartCardError::InvalidData("missing APDU status".into()));
        };
        let status = u16::from_be_bytes([*hi, *lo]);
        data.truncate(data.len() - 2);
        Ok((data, status))
    }
}
