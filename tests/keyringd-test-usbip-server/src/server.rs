use crate::{Device, export::Export, usb_ip_connection::UsbIpConnection};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeMap,
    net::{SocketAddr, TcpListener},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{oneshot, watch},
};

type Devices = Arc<Mutex<BTreeMap<u16, Arc<Export>>>>;

/// A server owned by one scenario. The private runtime also serves synchronous UI drivers.
pub struct Server {
    address: SocketAddr,
    devices: Devices,
    stop: Option<oneshot::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Server {
    pub fn start() -> Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0))?;
        socket.set_nonblocking(true)?;
        let address = socket.local_addr()?;
        let devices = Devices::default();
        let registry = devices.clone();
        let (stop, mut shutdown) = oneshot::channel();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let worker = thread::spawn(move || {
            runtime.block_on(async move {
                let listener =
                    tokio::net::TcpListener::from_std(socket).expect("bound TCP listener");
                loop {
                    tokio::select! {
                        _ = &mut shutdown => break,
                        next = listener.accept() => {
                            let Ok((stream, _)) = next else { break };
                            tokio::spawn(Self::serve(stream, registry.clone()));
                        }
                    }
                }
            })
        });
        Ok(Self {
            address,
            devices,
            stop: Some(stop),
            worker: Some(worker),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn attach(&self, number: u16, device: Arc<dyn Device>) -> Result<()> {
        let mut devices = self.devices.lock().unwrap();
        ensure!(
            number != 0 && !devices.contains_key(&number),
            "invalid or duplicate USB device number"
        );
        devices.insert(
            number,
            Arc::new(Export {
                device,
                number,
                session: tokio::sync::Mutex::new(()),
                removed: watch::channel(false).0,
            }),
        );
        Ok(())
    }

    pub fn detach(&self, number: u16) -> bool {
        if let Some(export) = self.devices.lock().unwrap().remove(&number) {
            export.removed.send_replace(true);
            true
        } else {
            false
        }
    }

    async fn serve(mut socket: TcpStream, devices: Devices) -> Result<()> {
        socket.set_nodelay(true)?;
        let command = socket.read_u32().await?;
        ensure!(socket.read_u32().await? == 0);
        match command {
            0x01118005 => {
                let mut reply = vec![1, 17, 0, 5, 0, 0, 0, 0];
                {
                    let devices = devices.lock().unwrap();
                    reply.extend_from_slice(&(devices.len() as u32).to_be_bytes());
                    for dev in devices.values() {
                        reply.extend(dev.record(true));
                    }
                }
                socket.write_all(&reply).await?;
            }
            0x01118003 => {
                let mut id = [0; 32];
                socket.read_exact(&mut id).await?;
                let name = std::str::from_utf8(&id)?.trim_end_matches('\0');
                let device = devices
                    .lock()
                    .unwrap()
                    .values()
                    .find(|d| d.bus_id() == name)
                    .cloned();
                let Some(device) = device else {
                    socket.write_all(&[1, 17, 0, 3, 0, 0, 0, 1]).await?;
                    return Ok(());
                };
                let mut removed = device.removed.subscribe();
                // A new import can arrive before the previous socket's EOF is processed.
                let Ok(_session) =
                    tokio::time::timeout(Duration::from_secs(1), device.session.lock()).await
                else {
                    socket.write_all(&[1, 17, 0, 3, 0, 0, 0, 1]).await?;
                    return Ok(());
                };
                tokio::select! {
                    biased;
                    _ = removed.wait_for(|v| *v) => Ok(()),
                    result = Self::import(socket, &device) => result
                }?;
            }
            _ => anyhow::bail!("unsupported USB/IP command"),
        }
        Ok(())
    }

    async fn import(mut socket: TcpStream, device: &Export) -> Result<()> {
        let mut reply = vec![1, 17, 0, 3, 0, 0, 0, 0];
        reply.extend(device.record(false));
        socket.write_all(&reply).await?;
        UsbIpConnection::new(device).run(socket).await
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
