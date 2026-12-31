use super::super::PinPromptWindowDriver;
use crate::application::platform::windows::UiDriver;
use anyhow::Result;
use std::path::PathBuf;
use windows::Win32::UI::Accessibility::IUIAutomationElement;

const TITLE: &str = "Enter your PIV PIN";

pub struct WindowsPinPromptWindow<'a> {
    driver: &'a UiDriver,
    window: IUIAutomationElement,
    pid: u32,
}

impl<'a> WindowsPinPromptWindow<'a> {
    pub(crate) fn wait_for(driver: &'a UiDriver, pid: u32) -> Result<Self> {
        let window = driver.window_named(pid, TITLE)?;
        driver.wait("PIV PIN field", || {
            Ok((driver.security_edit_count(&window)? == 1).then_some(()))
        })?;
        Ok(Self {
            driver,
            window,
            pid,
        })
    }
}

impl PinPromptWindowDriver for WindowsPinPromptWindow<'_> {
    fn screenshot(&self) -> Result<PathBuf> {
        self.driver.capture(&self.window)
    }
    fn enter_pin(&self, pin: &str) -> Result<()> {
        self.driver.type_security_edit(&self.window, 0, pin)
    }
    fn submit(&self) -> Result<()> {
        self.driver.wait_enabled_named(&self.window, "Continue")?;
        self.driver.invoke_named(&self.window, "Continue")
    }
    fn wait_closed(&self) -> Result<()> {
        self.driver.wait_window_absent(self.pid, TITLE)
    }
}
