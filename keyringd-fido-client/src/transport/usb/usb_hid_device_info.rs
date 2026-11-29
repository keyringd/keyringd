use super::UsbHidDeviceHandle;
/// USB backend enumeration result containing a backend-defined handle and display information.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UsbHidDeviceInfo {
    pub handle: UsbHidDeviceHandle,
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
}
