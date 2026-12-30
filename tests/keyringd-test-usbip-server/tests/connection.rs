use keyringd_test_usbip_server::{Device, Server, Session};
use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
    time::Duration,
};

struct Loopback(Option<Vec<u8>>);
impl Device for Loopback {
    fn descriptor(&self) -> [u8; 18] {
        [0; 18]
    }
    fn configuration(&self) -> Vec<u8> {
        vec![9, 2, 9, 0, 0, 1, 0, 128, 50]
    }
    fn strings(&self) -> Vec<String> {
        vec![]
    }
    fn open(&self) -> Box<dyn Session> {
        Box::new(Self(None))
    }
}
impl Session for Loopback {
    fn transfer(
        &mut self,
        ep: u8,
        _: [u8; 8],
        data: &[u8],
        _: usize,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        if ep == 0x81 {
            Ok(self.0.take())
        } else {
            self.0 = Some(data.to_vec());
            Ok(Some(vec![]))
        }
    }
}
fn import(server: &Server) -> TcpStream {
    let mut s = TcpStream::connect(server.address()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut request = [0; 40];
    request[..11].copy_from_slice(b"\x01\x11\x80\x03\0\0\0\x001-1");
    s.write_all(&request).unwrap();
    s.read_exact(&mut [0; 320]).unwrap();
    s
}
fn submit(s: &mut TcpStream, seq: u8, direction: u8) {
    let mut header = [0; 48];
    header[3] = 1;
    header[7] = seq;
    header[15] = direction;
    header[19] = 1;
    header[27] = 1;
    s.write_all(&header).unwrap();
}
keyringd_testkit::scenario! {
    group "Virtual USB/IP device" {
        case "Unplug while an interrupt read is pending" {
            verify "unlink only the selected transfer and reset the session on reattach" {
                let server = Server::start().unwrap();
                let device = Arc::new(Loopback(None));
                server.attach(1, device.clone()).unwrap();
                let mut s = import(&server);
                submit(&mut s, 1, 1);
                submit(&mut s, 2, 1);
                let mut unlink = [0; 48];
                unlink[3] = 2;
                unlink[7] = 3;
                unlink[23] = 1;
                s.write_all(&unlink).unwrap();
                let mut reply = [0; 48];
                s.read_exact(&mut reply).unwrap();
                assert_eq!((reply[3], reply[7]), (4, 3));
                assert_eq!(reply[20..24], (-104i32).to_be_bytes());
                submit(&mut s, 4, 0);
                s.write_all(&[42]).unwrap();
                s.read_exact(&mut reply).unwrap();
                assert_eq!(reply[7], 4);
                s.read_exact(&mut reply).unwrap();
                assert_eq!(reply[7], 2);
                let mut data = [0];
                s.read_exact(&mut data).unwrap();
                assert_eq!(data, [42]);
                submit(&mut s, 5, 1);
                assert!(server.detach(1));
                assert!(s.read_exact(&mut reply).is_err());
                server.attach(1, device).unwrap();
                for _ in 0..32 {
                    drop(import(&server));
                }
            }
        }
    }
}
