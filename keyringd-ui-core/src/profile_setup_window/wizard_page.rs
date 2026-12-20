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
    pub(super) fn preparation_page(
        location: keyringd_core::application::RoamingKeyLocation,
    ) -> Self {
        use keyringd_core::application::RoamingKeyLocation;
        match location {
            RoamingKeyLocation::SecurityKey => Self::UsbMethod,
            RoamingKeyLocation::PhoneOrTablet => Self::PhonePreparation,
        }
    }
}
