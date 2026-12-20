use anyhow::{Result, ensure};
use keyringd_system_tests::application::SystemTestApplication;
use keyringd_system_tests::application::features::profile_setup::ProfileFormPageDriver;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWindowDriver;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWizardDriver;
use keyringd_system_tests::environment::SystemTestEnvironment;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);

pub fn assert_content(
    environment: &mut impl SystemTestEnvironment,
    name: &str,
    existing: bool,
) -> Result<()> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let form = environment
            .application()
            .profile_setup_window()
            .wizard()?
            .observe()?;
        let title = if existing {
            "Which type of key did you use?"
        } else {
            "Create a Passkey"
        };
        if (form.heading == title || form.texts.iter().any(|text| text == title))
            && !form.texts.iter().any(|text| text.contains(name.trim()))
        {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "expected {title:?} for existing={existing} without profile name {name:?} in progress: {form:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub fn capture_page(
    environment: &mut impl SystemTestEnvironment,
    heading: &str,
    name: &str,
) -> Result<()> {
    super::progress::assert_when_ready(environment, |page| {
        ensure!(
            page.heading == heading || page.texts.iter().any(|text| text == heading),
            "expected {heading:?}: {page:?}"
        );
        Ok(())
    })?;
    // Allow the native page transition animations to settle before capture.
    std::thread::sleep(Duration::from_millis(500));
    environment.application().capture_screenshot(name)
}

pub fn assert_create_enabled(
    environment: &mut impl SystemTestEnvironment,
    enabled: bool,
) -> Result<()> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let form = environment
            .application()
            .profile_setup_window()
            .wizard()?
            .profile_form_page()?
            .content()?;
        if form.create_enabled == enabled {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "Create did not reach enabled={enabled}: {form:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub fn assert_message(environment: &mut impl SystemTestEnvironment, message: &str) -> Result<()> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let form = environment
            .application()
            .profile_setup_window()
            .wizard()?
            .profile_form_page()?
            .content()?;
        if form.messages.iter().any(|text| text == message) && form.create_enabled {
            return Ok(());
        }
        ensure!(
            Instant::now() < deadline,
            "form did not display {message:?} with Create available: {form:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub fn assert_error(environment: &mut impl SystemTestEnvironment, message: &str) -> Result<()> {
    assert_message(environment, message)?;
    ensure!(
        environment
            .application()
            .profile_setup_window()
            .wizard()?
            .profile_form_page()?
            .content()?
            .create_label
            == "Try again",
        "the failed setup must offer Try again"
    );
    Ok(())
}

pub fn submit_creation(environment: &mut impl SystemTestEnvironment, name: &str) -> Result<()> {
    start(environment, name, false, false)
}
pub fn submit_recovery(environment: &mut impl SystemTestEnvironment, name: &str) -> Result<()> {
    start(environment, name, true, false)
}
pub fn start(
    environment: &mut impl SystemTestEnvironment,
    name: &str,
    existing: bool,
    phone: bool,
) -> Result<()> {
    choose_location(environment, name, existing, phone)?;
    if phone {
        return if existing {
            Ok(())
        } else {
            show_qr(environment)
        };
    }
    let mut window = environment.application().profile_setup_window();
    let mut setup = window.wizard()?;
    let mut page = setup.profile_form_page()?;
    page.select_usb_method(false)?;
    page.submit()
}

pub fn show_qr(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    super::progress::assert_when_ready(environment, |p| {
        ensure!(
            p.heading == "Create a Passkey" || p.texts.iter().any(|s| s == "Create a Passkey"),
            "expected phone preparation: {p:?}"
        );
        Ok(())
    })?;
    submit(environment)
}

pub fn choose_location(
    environment: &mut impl SystemTestEnvironment,
    name: &str,
    existing: bool,
    phone: bool,
) -> Result<()> {
    let mut window = environment.application().profile_setup_window();
    let mut setup = window.wizard()?;
    let mut page = setup.profile_form_page()?;
    page.enter_profile_name(name)?;
    page.submit()?;
    if existing {
        page.select_existing_passkey()?;
    } else {
        page.select_new_passkey()?;
    }
    page.submit()?;
    page.select_location(phone)?;
    page.submit()
}

pub fn create_device_key(environment: &mut impl SystemTestEnvironment, p384: bool) -> Result<()> {
    super::progress::assert_when_ready(environment, |p| {
        ensure!(
            p.heading == "Set up your Device Key"
                || p.texts.iter().any(|s| s == "Set up your Device Key"),
            "expected Device Key settings: {p:?}"
        );
        Ok(())
    })?;
    let mut window = environment.application().profile_setup_window();
    let mut wizard = window.wizard()?;
    let mut page = wizard.profile_form_page()?;
    if p384 {
        page.show_advanced_settings()?;
        page.select_p384_signature_format()?;
        page.close_settings(true)?;
    }
    page.submit()
}

pub fn submit(environment: &mut impl SystemTestEnvironment) -> Result<()> {
    environment
        .application()
        .profile_setup_window()
        .wizard()?
        .profile_form_page()?
        .submit()
}
