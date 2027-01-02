use super::super::ProfileFormPageDriver;
use crate::application::features::profile_setup::UsbKeyMethod;
use crate::application::platform::windows::UiDriver;
use anyhow::{Context, Result};
use windows::Win32::UI::Accessibility::IUIAutomationElement;
pub struct ProfileFormPage<'a> {
    pub(super) pid: u32,
    pub(super) driver: &'a UiDriver,
    pub(super) window: IUIAutomationElement,
}
impl ProfileFormPage<'_> {
    fn settings(&self) -> Result<IUIAutomationElement> {
        self.driver.window_named(self.pid, "Signature format")
    }
    fn wait_create_enabled(&self, enabled: bool) -> Result<()> {
        self.driver
            .wait_visible(&self.window, "profile-setup-create")?;
        self.driver
            .wait_enabled(&self.window, "profile-setup-create", enabled)
    }
}
impl ProfileFormPageDriver for ProfileFormPage<'_> {
    fn enter_profile_name(&self, name: &str) -> Result<()> {
        self.driver
            .set_value(&self.window, "profile-setup-name", name)?;
        Ok(())
    }
    fn show_ca_settings(&self) -> Result<()> {
        self.driver
            .invoke(&self.window, "profile-setup-advanced-settings")
            .context("open signature settings")?;
        self.driver
            .wait_visible_named(&self.settings()?, "CA signature format")
    }
    fn show_advanced_settings(&self) -> Result<()> {
        self.driver
            .invoke(&self.window, "profile-setup-advanced-settings")
            .context("open signature settings")?;
        self.driver
            .wait_visible_named(&self.settings()?, "SSH authentication signature format")
    }
    fn capture_settings(&self, name: &str) -> Result<()> {
        keyringd_testkit::record_image(name, self.driver.capture(&self.settings()?)?)
    }
    fn close_settings(&self, apply: bool) -> Result<()> {
        self.driver
            .invoke_named(&self.settings()?, if apply { "OK" } else { "Cancel" })
            .context("dismiss signature settings")?;
        self.driver.wait_window_absent(self.pid, "Signature format")
    }
    fn select_p384_ca_format(&self) -> Result<()> {
        self.select_p384_signature_format()
    }
    fn select_p384_signature_format(&self) -> Result<()> {
        self.driver
            .select_option(&self.settings()?, "signature-options", 1)
            .context("select P-384 in signature settings")
    }
    fn select_new_roaming_key(&self) -> Result<()> {
        self.driver
            .wait_visible(&self.window, "profile-setup-passkey-choice")?;
        self.driver
            .select_option(&self.window, "profile-setup-passkey-choice", 0)
    }
    fn select_existing_roaming_key(&self) -> Result<()> {
        self.driver
            .wait_visible(&self.window, "profile-setup-passkey-choice")?;
        self.driver
            .select_option(&self.window, "profile-setup-passkey-choice", 1)
    }
    fn select_usb_method(&self, method: UsbKeyMethod) -> Result<()> {
        self.driver
            .wait_visible(&self.window, "profile-setup-usb-method")?;
        self.driver.select_option(
            &self.window,
            "profile-setup-usb-method",
            match method {
                UsbKeyMethod::Passkey => 0,
                UsbKeyMethod::Piv => 1,
            },
        )
    }
    fn select_location(&self, phone: bool) -> Result<()> {
        self.driver
            .wait_visible(&self.window, "profile-setup-location")?;
        self.driver.select_option(
            &self.window,
            "profile-setup-location",
            if phone { 0 } else { 1 },
        )
    }
    fn submit(&mut self) -> Result<()> {
        // ValuePattern returns before the product callback updates button state.
        self.wait_create_enabled(true)?;
        self.driver.invoke(&self.window, "profile-setup-create")
    }
    fn content(&mut self) -> Result<super::super::ProfileSetupForm> {
        if self
            .driver
            .contains_automation_id(&self.window, "profile-setup-notice")?
        {
            let notice = self.driver.element(&self.window, "profile-setup-notice")?;
            if !unsafe { notice.CurrentName()? }.is_empty() {
                self.driver
                    .reveal_at_bottom(&self.window, "profile-setup-notice")?;
            }
        }
        let create = self.driver.element(&self.window, "profile-setup-create")?;
        unsafe {
            Ok(super::super::ProfileSetupForm {
                create_enabled: create.CurrentIsEnabled()?.as_bool(),
                create_label: create.CurrentName()?.display().to_string(),
                messages: self
                    .driver
                    .visible_texts(&self.window)
                    .context("observe profile setup visible text")?,
            })
        }
    }
}
