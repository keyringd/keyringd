use super::{completion, form};
use anyhow::{Result, ensure};
use keyringd_system_tests::application::features::{
    pin_prompt_window::PinPromptWindowDriver, profile_setup::CompletionPageDriver,
};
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

/// Prepare a profile on a fresh card through the same wizard as a user.
pub fn enroll(environment: &mut impl SystemTestEnvironment, name: &str) -> Result<()> {
    environment.application().profile_setup_window().open()?;
    submit_creation(environment, name)?;
    set_initial_pin(environment)?;
    form::create_device_key(environment, false)?;
    enter_pin(environment)?;
    finish(environment, "Original PIV profile")
}

pub fn finish(environment: &mut impl SystemTestEnvironment, screenshot: &str) -> Result<()> {
    completion::wait_for(environment)?;
    environment.application().capture_screenshot(screenshot)?;
    environment
        .application()
        .profile_setup_window()
        .wizard()?
        .completion_page()?
        .done()
}

pub fn submit_p384_creation(
    environment: &mut impl SystemTestEnvironment,
    name: &str,
) -> Result<()> {
    form::choose_location(environment, name, false, false)?;
    let mut window = environment.application().profile_setup_window();
    let mut wizard = window.wizard()?;
    let mut page = wizard.profile_form_page()?;
    page.select_usb_method(UsbKeyMethod::Piv)?;
    page.show_ca_settings()?;
    page.select_p384_piv_ca_format()?;
    page.capture_settings("PIV CA with P-384 selected")?;
    page.close_settings(true)?;
    page.submit()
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

pub fn enter_existing_pin(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    submit_pin(environment, PIN, "PIV PIN for key creation")
}

pub fn enter_incorrect_pin(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    submit_pin(environment, "111111", "PIV PIN before rejected attempt")
}

pub fn enter_pin(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    submit_pin(environment, PIN, "PIV PIN for Device Key approval")
}

fn submit_pin(
    environment: &mut impl SystemTestEnvironment,
    pin: &str,
    screenshot: &str,
) -> Result<()> {
    form::capture_page(environment, "Enter your PIV PIN", screenshot)?;
    environment
        .application()
        .profile_setup_window()
        .wizard()?
        .interaction_page()?
        .enter_piv_pin(pin)
}

pub fn approve_prompt(prompt: &impl PinPromptWindowDriver, screenshot: &str) -> Result<()> {
    prompt.capture_screenshot(screenshot)?;
    prompt.enter_pin(PIN)?;
    prompt.submit()?;
    prompt.wait_closed()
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
