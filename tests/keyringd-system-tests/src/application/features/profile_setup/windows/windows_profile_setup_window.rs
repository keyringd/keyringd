use super::WindowsProfileSetupWizard;
use crate::application::features::navigation::windows::UiApplication;
use crate::application::platform::windows::UiDriver;
use anyhow::Result;
pub struct WindowsProfileSetupWindow<'a> {
    driver: &'a UiDriver,
    pid: u32,
}
impl<'a> WindowsProfileSetupWindow<'a> {
    pub(crate) fn new(driver: &'a UiDriver, pid: u32) -> Self {
        Self { driver, pid }
    }
}
impl super::super::ProfileSetupWindowDriver for WindowsProfileSetupWindow<'_> {
    type Wizard<'a>
        = WindowsProfileSetupWizard<'a>
    where
        Self: 'a;
    fn screenshot(&self) -> Result<std::path::PathBuf> {
        self.driver
            .capture(&self.driver.window_named(self.pid, "Create SSH Profile")?)
    }
    fn open(&mut self) -> Result<()> {
        UiApplication::new(self.driver, self.pid)
            .profiles_window()?
            .start_profile_creation()?;
        Ok(())
    }
    fn close(&mut self) -> Result<()> {
        let window = self.driver.window_named(self.pid, "Create SSH Profile")?;
        if self
            .driver
            .visible_element_by_id(&window, "profile-setup-cancel")?
            .is_some()
        {
            self.driver.invoke(&window, "profile-setup-cancel")?;
        } else {
            self.driver.close_window(&window)?;
        }
        self.driver
            .wait_window_absent(self.pid, "Create SSH Profile")?;
        self.driver
            .wait_window_enabled(&self.driver.window_named(self.pid, "Keyringd")?, true)
    }
    fn wizard(&mut self) -> Result<Self::Wizard<'_>> {
        self.driver.window_named(self.pid, "Create SSH Profile")?;
        Ok(WindowsProfileSetupWizard::new(self.driver, self.pid))
    }
}
