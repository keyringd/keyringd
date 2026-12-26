use crate::scenario_steps::{
    profile_management::public_keys,
    profile_setup::{completion, form},
};
use anyhow::Result;
use keyringd_system_tests::ssh::{SshServers, SshSession, SshTestServer};
use keyringd_system_tests::{
    application::{
        ApplicationConfiguration, SystemTestApplication,
        features::profile_setup::{
            CompletionPageDriver, PasskeySelectionPageDriver, ProfileFormPageDriver,
            ProfileSetupInteractionPageDriver, ProfileSetupWindowDriver, ProfileSetupWizardDriver,
        },
    },
    authenticator::PivReader,
    environment::{NativeSystemTestEnvironment, SystemTestEnvironment},
};
use keyringd_testkit::scenario;

const PIN: &str = "654321";

fn start() -> Result<(NativeSystemTestEnvironment, PivReader)> {
    let mut environment = NativeSystemTestEnvironment::new()?;
    let reader = PivReader::attach()?;
    let config = ApplicationConfiguration {
        #[cfg(not(target_os = "linux"))]
        piv_reader: Some(reader.address()),
        ..Default::default()
    };
    environment.application().start(config)?;
    Ok((environment, reader))
}

fn choose_piv(
    environment: &mut NativeSystemTestEnvironment,
    name: &str,
    existing: bool,
) -> Result<()> {
    environment.application().profile_setup_window().open()?;
    form::choose_location(environment, name, existing, false)?;
    let mut window = environment.application().profile_setup_window();
    let mut wizard = window.wizard()?;
    let mut page = wizard.profile_form_page()?;
    page.select_usb_method(true)?;
    page.submit()
}

fn enter_pin(environment: &mut NativeSystemTestEnvironment, new: bool) -> Result<()> {
    environment
        .application()
        .profile_setup_window()
        .wizard()?
        .interaction_page()?
        .enter_piv_pin(PIN, new)
}

fn authorize(environment: &mut NativeSystemTestEnvironment) -> Result<()> {
    form::create_device_key(environment, false)?;
    enter_pin(environment, false)?;
    completion::wait_for(environment)?;
    let mut window = environment.application().profile_setup_window();
    window.capture_screenshot("PIV profile created")?;
    window.wizard()?.completion_page()?.done()
}

fn select_key(environment: &mut NativeSystemTestEnvironment) -> Result<()> {
    let mut window = environment.application().profile_setup_window();
    // The only recovery candidate is selected by default.
    window
        .wizard()?
        .passkey_selection_page()?
        .continue_recovery()
}

scenario! {
    group "Profile Setup / PIV" {
        case "Enroll a factory-state USB PIV key and authenticate with its Device Certificate" {
            given "A virtual CCID reader with factory settings" {
                let (mut environment, reader) = start().unwrap();
            }
            when "Set the initial PIN and authorize the Device Key" {
                choose_piv(&mut environment, "piv-created", false).unwrap();
                enter_pin(&mut environment, true).unwrap();
                authorize(&mut environment).unwrap();
            }
            then "The stored profile uses the PIV Roaming Key" {
                let stored = environment.application().stored_profiles().unwrap();
                assert_eq!(stored.len(), 1);
                assert_eq!(stored[0]["displayName"], "piv-created");
                assert_eq!(stored[0]["roamingKey"]["type"], "piv");
            }
            when "Disconnect the reader and connect to an SSH server trusting only the PIV CA" {
                reader.detach().unwrap();
                let ca = public_keys::copy_ca(&mut environment, "piv-created").unwrap();
                let identity = environment.application().agent_identities().unwrap().into_iter()
                    .find(|id| id.algorithm == "ecdsa-sha2-nistp256-cert-v01@openssh.com").unwrap();
                let server = environment.ssh_servers().start(&ca).unwrap();
                let connection = server.start_client(
                    &environment.application().agent_endpoint().unwrap(),
                    &identity,
                    "echo keyringd-ssh-ok",
                ).unwrap().finish().unwrap();
            }
            then "The Device Certificate authenticates without the reader" {
                connection.assert_authenticated(&identity);
            }
        }
        case "Recover the same PIV CA on another device" {
            given "An enrolled card and a blank local profile store" {
                let (mut environment, reader) = start().unwrap();
                choose_piv(&mut environment, "original", false).unwrap();
                enter_pin(&mut environment, true).unwrap();
                authorize(&mut environment).unwrap();
                let original = environment.application().stored_profiles().unwrap().remove(0);
                environment.application().reset_profiles().unwrap();
            }
            when "Select the key from its recovery certificate and approve a new Device Key" {
                choose_piv(&mut environment, "recovered", true).unwrap();
                select_key(&mut environment).unwrap();
                authorize(&mut environment).unwrap();
            }
            then "Only the Device Key changes" {
                let saved = environment.application().stored_profiles().unwrap();
                assert_eq!(saved.len(), 1);
                assert_eq!(saved[0]["roamingKey"], original["roamingKey"]);
                assert_ne!(saved[0]["deviceKey"], original["deviceKey"]);
                reader.detach().unwrap();
            }
        }
        case "Recover from a card without a Keyringd certificate" {
            given "An empty virtual card" {
                let (mut environment, reader) = start().unwrap();
            }
            when "Search the card for an existing PIV key" {
                choose_piv(&mut environment, "missing", true).unwrap();
            }
            then "Offer retry without saving a profile" {
                form::assert_error(&mut environment, "PIV key not found.").unwrap();
                assert!(environment.application().stored_profiles().unwrap().is_empty());
                reader.detach().unwrap();
            }
        }
    }
}
