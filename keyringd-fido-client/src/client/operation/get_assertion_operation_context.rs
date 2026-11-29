use super::operation_context::OperationContext;
use crate::TransportSelection;
use crate::client::PreparedAssertion;

pub(crate) struct GetAssertionOperationContext<'a> {
    pub(crate) operation: OperationContext<'a>,
    pub(crate) prepared: &'a PreparedAssertion,
    pub(crate) usb_device_handle: Option<crate::usb::UsbHidDeviceHandle>,
    pub(crate) transport_selection: Option<TransportSelection>,
}

impl<'a> GetAssertionOperationContext<'a> {
    pub(crate) fn new(
        prepared: &'a PreparedAssertion,
        operation: OperationContext<'a>,
        transport_selection: Option<TransportSelection>,
        usb_device_handle: Option<crate::usb::UsbHidDeviceHandle>,
    ) -> Self {
        Self {
            operation,
            prepared,
            transport_selection: if usb_device_handle.is_some() {
                Some(TransportSelection::Usb)
            } else {
                transport_selection
            },
            usb_device_handle,
        }
    }
}
