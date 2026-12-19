#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WizardPage {
    #[default]
    Name,
    Intent,
    Source,
    PhonePreparation,
    UsbMethod,
    Device,
    Approval,
    Done,
}

impl WizardPage {
    pub(super) fn creation_page(transport: keyringd_core::application::PasskeyTransport) -> Self {
        use keyringd_core::application::PasskeyTransport;
        match transport {
            PasskeyTransport::Usb => Self::UsbMethod,
            PasskeyTransport::Hybrid => Self::PhonePreparation,
            PasskeyTransport::Automatic => Self::Source,
        }
    }
}
