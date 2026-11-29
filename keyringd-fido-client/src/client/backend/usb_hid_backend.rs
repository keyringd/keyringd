use crate::usb::{HidPacketIo, UsbHidDeviceHandle, UsbHidDeviceInfo, UsbHidError};
use futures_util::future::BoxFuture;
/// FIDO HID device enumeration and the interface that opens packet I/O for the specified device.
/// The device handle is interpreted by the backend that issued it and remains valid while the device stays connected. Enumeration alone does not occupy the connection.
/// I/O handles CTAPHID packets excluding report IDs. The client will build, initialize, and select CTAP channels.
/// Indicates that the I/O errors that have been confirmed to disconnect the open connection are reconnectable with `UsbHidError::disconnected`.
pub trait UsbHidBackend: Send + Sync {
    fn enumerate(&self) -> BoxFuture<'_, Result<Vec<UsbHidDeviceInfo>, UsbHidError>>;
    fn open<'a>(
        &'a self,
        handle: &'a UsbHidDeviceHandle,
    ) -> BoxFuture<'a, Result<Box<dyn HidPacketIo<Error = UsbHidError>>, UsbHidError>>;
}
