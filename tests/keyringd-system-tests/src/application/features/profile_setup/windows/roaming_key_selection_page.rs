use crate::application::platform::windows::UiDriver;
use anyhow::Result;
use windows::Win32::UI::Accessibility::IUIAutomationElement;

pub struct RoamingKeySelectionPage<'a> {
    pub(super) driver: &'a UiDriver,
    pub(super) window: IUIAutomationElement,
}
impl super::super::RoamingKeySelectionPageDriver for RoamingKeySelectionPage<'_> {
    fn candidate_labels(&self) -> Result<Vec<String>> {
        let group = self
            .driver
            .element(&self.window, "profile-setup-passkey-candidates")?;
        self.driver.visible_radio_labels(&group)
    }
    fn select_roaming_key(&self, label: &str) -> Result<()> {
        self.driver.select_named_radio(&self.window, label)
    }
    fn continue_recovery(&self) -> Result<()> {
        self.driver
            .invoke(&self.window, "profile-setup-select-passkey")
    }
}
