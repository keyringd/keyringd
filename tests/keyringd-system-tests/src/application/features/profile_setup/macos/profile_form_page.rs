use crate::application::features::profile_setup::ProfileFormPageDriver;
use crate::application::features::profile_setup::UsbKeyMethod;
use crate::application::platform::macos::UiDriver;
use anyhow::Result;
use anyhow::ensure;
const NAME: &str = "profile-setup.name";
const CREATE: &str = "profile-setup.create";
const USE_EXISTING_PASSKEY: &str = "profile-setup.use-existing-passkey";
pub struct ProfileFormPage<'a> {
    pub(super) driver: UiDriver<'a>,
}
impl ProfileFormPage<'_> {
    fn settings(&self) -> UiDriver<'_> {
        self.driver.in_sheet(super::HEADING)
    }
}
impl ProfileFormPageDriver for ProfileFormPage<'_> {
    fn enter_profile_name(&self, name: &str) -> Result<()> {
        let entered = self.driver.enter_text(NAME, name)?;
        ensure!(
            entered == name,
            "the profile name field holds {entered:?} after entering {name:?}"
        );
        Ok(())
    }
    #[cfg(target_os = "macos")]
    fn toggle_local_authentication(&self, expected: bool) -> Result<()> {
        let id = "profile-setup.local-auth";
        self.driver
            .wait_value(id, if expected { "0" } else { "1" })?;
        self.driver.press(id)?;
        self.driver.wait_value(id, if expected { "1" } else { "0" })
    }
    fn select_usb_method(&self, method: UsbKeyMethod) -> Result<()> {
        let id = if method == UsbKeyMethod::Piv {
            "profile-setup.usb-piv"
        } else {
            "profile-setup.usb-passkey"
        };
        self.driver
            .wait_until(id, "to be visible", |e| e.hidden == Some(false))?;
        self.driver.press(id)?;
        self.driver
            .wait_until(id, "to be selected", |e| e.value.as_deref() == Some("1"))?;
        Ok(())
    }
    fn select_location(&self, phone: bool) -> Result<()> {
        let id = if phone {
            "profile-setup.phone"
        } else {
            "profile-setup.usb"
        };
        self.driver
            .wait_until(id, "to be visible", |e| e.hidden == Some(false))?;
        self.driver.press(id)?;
        self.driver.wait_until(id, "to be selected", |element| {
            element.value.as_deref() == Some("1")
        })?;
        Ok(())
    }
    fn submit(&mut self) -> Result<()> {
        self.driver
            .wait_until(CREATE, "to be enabled", |e| e.enabled == Some(true))?;
        self.driver.press(CREATE)
    }
    fn show_ca_settings(&self) -> Result<()> {
        self.driver.press("profile-setup.advanced-settings")?;
        self.settings().wait_for("profile-setup.ca-p256")?;
        Ok(())
    }
    fn show_advanced_settings(&self) -> Result<()> {
        self.driver.press("profile-setup.advanced-settings")?;
        self.settings()
            .wait_until("profile-setup.sk-format", "to become visible", |element| {
                element.hidden == Some(false)
            })?;
        Ok(())
    }
    fn capture_settings(&self, name: &str) -> Result<()> {
        keyringd_testkit::record_image(name, self.driver.capture("profile-setup.apply")?)
    }
    fn close_settings(&self, apply: bool) -> Result<()> {
        self.settings().press(if apply {
            "profile-setup.apply"
        } else {
            "profile-setup.dismiss-settings"
        })?;
        self.settings().wait_absent("profile-setup.apply")?;
        Ok(())
    }
    fn select_p384_ca_format(&self) -> Result<()> {
        self.settings().press("profile-setup.ca-p384")
    }
    fn select_p384_signature_format(&self) -> Result<()> {
        self.settings().press("profile-setup.ecdsa-p384-format")
    }
    fn content(&mut self) -> Result<super::super::ProfileSetupForm> {
        let create = self.driver.wait_for(CREATE)?;
        let mut messages = Vec::new();
        if let Some(status) = self.driver.find_element("profile-setup.status")?
            && status.hidden != Some(true)
            && let Some(value) = status.value
        {
            messages.push(value);
        }
        Ok(super::super::ProfileSetupForm {
            create_enabled: create
                .enabled
                .ok_or_else(|| anyhow::anyhow!("Create has no enabled state"))?,
            create_label: create
                .title
                .ok_or_else(|| anyhow::anyhow!("Create has no title"))?,
            messages,
        })
    }
    fn select_new_roaming_key(&self) -> Result<()> {
        self.driver.press("profile-setup.create-new-passkey")
    }

    fn select_existing_roaming_key(&self) -> Result<()> {
        self.driver.press(USE_EXISTING_PASSKEY)
    }
}
