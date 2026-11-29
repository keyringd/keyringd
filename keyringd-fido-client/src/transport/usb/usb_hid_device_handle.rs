/// A backend-defined handle for reopening the same currently connected USB HID device.
/// The issuing backend is the only component that interprets the value.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct UsbHidDeviceHandle(Vec<u8>);
impl UsbHidDeviceHandle {
    pub fn new(value: impl Into<Vec<u8>>) -> Self {
        Self(value.into())
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}
