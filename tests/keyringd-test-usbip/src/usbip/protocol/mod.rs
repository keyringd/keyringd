//! USB/IP management messages, device records, and transfer framing.
pub(crate) mod management;
pub(super) mod transfer;
mod usb_ip_device_record;
pub(crate) use usb_ip_device_record::UsbIpDeviceRecord;
