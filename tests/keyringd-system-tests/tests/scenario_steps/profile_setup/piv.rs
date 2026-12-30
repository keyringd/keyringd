use super::form;
use anyhow::{Result, ensure};
use keyringd_system_tests::{
    application::{
        ApplicationConfiguration, SystemTestApplication,
        features::profile_setup::{
            ProfileFormPageDriver, ProfileSetupInteractionPageDriver, ProfileSetupWindowDriver,
            ProfileSetupWizardDriver, RoamingKeySelectionPageDriver, UsbKeyMethod,
        },
    },
    authenticator::PivReader,
    environment::{NativeSystemTestEnvironment, SystemTestEnvironment},
};

const PIN: &str = "654321";

pub fn start() -> Result<(NativeSystemTestEnvironment, PivReader)> {
    let mut environment = NativeSystemTestEnvironment::new()?;
    let reader = PivReader::attach()?;
    environment.application().start(ApplicationConfiguration {
        #[cfg(not(target_os = "linux"))]
        piv_reader: Some(reader.address()),
        ..Default::default()
    })?;
    Ok((environment, reader))
}

pub fn submit_creation(environment: &mut impl SystemTestEnvironment, name: &str) -> Result<()> {
    form::choose_location(environment, name, false, false)?;
    select_piv(environment)
}

pub fn submit_recovery(environment: &mut impl SystemTestEnvironment, name: &str) -> Result<()> {
    form::choose_location(environment, name, true, false)?;
    select_piv(environment)
}

fn select_piv(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    let mut window = environment.application().profile_setup_window();
    let mut wizard = window.wizard()?;
    let mut page = wizard.profile_form_page()?;
    page.select_usb_method(UsbKeyMethod::Piv)?;
    page.submit()
}

pub fn set_initial_pin(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    form::capture_page(
        environment,
        "Set up PIV on your YubiKey",
        "PIV initial setup",
    )?;
    environment
        .application()
        .profile_setup_window()
        .wizard()?
        .interaction_page()?
        .set_piv_pin(PIN)
}

pub fn enter_pin(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    form::capture_page(
        environment,
        "Enter your PIV PIN",
        "PIV PIN for Device Key approval",
    )?;
    environment
        .application()
        .profile_setup_window()
        .wizard()?
        .interaction_page()?
        .enter_piv_pin(PIN)
}

pub fn confirm_recovery(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    form::capture_page(environment, "Choose a PIV key", "PIV recovery candidates")?;
    let mut window = environment.application().profile_setup_window();
    let mut wizard = window.wizard()?;
    let page = wizard.roaming_key_selection_page()?;
    let labels = page.candidate_labels()?;
    ensure!(labels.len() == 1, "expected one PIV key, found {labels:?}");
    page.continue_recovery()
}
