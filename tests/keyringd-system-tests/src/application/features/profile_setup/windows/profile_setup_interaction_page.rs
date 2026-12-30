use super::super::{ProfileSetupInteractionPageDriver, ProfileSetupProgress};
use crate::application::platform::windows::UiDriver;
use anyhow::Result;
use windows::Win32::UI::Accessibility::IUIAutomationElement;
pub struct ProfileSetupInteractionPage<'a> {
    pub(super) driver: &'a UiDriver,
    pub(super) window: IUIAutomationElement,
}
impl ProfileSetupInteractionPageDriver for ProfileSetupInteractionPage<'_> {
    type QrView<'a>
        = super::ProfileSetupQrView<'a>
    where
        Self: 'a;
    fn qr_view(&mut self) -> Result<Self::QrView<'_>> {
        Ok(super::ProfileSetupQrView {
            driver: self.driver,
            window: self.window.clone(),
        })
    }
    fn content(&mut self) -> Result<ProfileSetupProgress> {
        super::observe_profile_setup(self.driver, &self.window)
    }
    fn set_piv_pin(&mut self, value: &str) -> Result<()> {
        self.submit_piv_pin(value, 2)
    }
    fn enter_piv_pin(&mut self, value: &str) -> Result<()> {
        self.submit_piv_pin(value, 1)
    }
}
impl ProfileSetupInteractionPage<'_> {
    fn submit_piv_pin(&mut self, value: &str, count: i32) -> Result<()> {
        self.driver.wait("PIV PIN fields", || {
            Ok((self.driver.security_edit_count(&self.window)? == count).then_some(()))
        })?;
        for index in 0..count {
            self.driver.type_security_edit(&self.window, index, value)?;
        }
        self.driver
            .wait_enabled(&self.window, "profile-setup-pin-submit", true)?;
        self.driver.invoke(&self.window, "profile-setup-pin-submit")
    }
}
