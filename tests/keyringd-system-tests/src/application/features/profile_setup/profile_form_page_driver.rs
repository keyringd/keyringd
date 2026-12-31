use super::ProfileSetupForm;
use crate::application::features::profile_setup::UsbKeyMethod;
use anyhow::Result;

pub trait ProfileFormPageDriver {
    fn content(&mut self) -> Result<ProfileSetupForm>;
    fn enter_profile_name(&self, name: &str) -> Result<()>;
    fn show_ca_settings(&self) -> Result<()>;
    fn show_advanced_settings(&self) -> Result<()>;
    fn capture_settings(&self, name: &str) -> Result<()>;
    fn close_settings(&self, apply: bool) -> Result<()>;
    fn select_p384_ca_format(&self) -> Result<()>;
    fn select_p384_piv_ca_format(&self) -> Result<()> {
        self.select_p384_ca_format()
    }
    fn select_p384_signature_format(&self) -> Result<()>;
    fn select_new_roaming_key(&self) -> Result<()>;
    fn select_existing_roaming_key(&self) -> Result<()>;
    fn select_usb_method(&self, method: UsbKeyMethod) -> Result<()>;
    fn select_location(&self, phone: bool) -> Result<()>;
    #[cfg(target_os = "macos")]
    fn toggle_local_authentication(&self, expected: bool) -> Result<()>;
    fn submit(&mut self) -> Result<()>;
}
