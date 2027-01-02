use crate::scenario_steps::profile_setup::{form, piv};
use keyringd_system_tests::{
    application::{SystemTestApplication, features::profile_setup::ProfileSetupWindowDriver},
    environment::SystemTestEnvironment,
};
use keyringd_testkit::scenario;

scenario! {
    group "Profile Recovery / PIV" {
        case "Recover from a card without a Keyringd certificate" {
            given "An empty virtual card" {
                let (mut environment, reader) = piv::start().unwrap();
            }
            when "Search the card for an existing PIV key" {
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_recovery(&mut environment, "missing").unwrap();
            }
            then "Offer retry without saving a profile" {
                form::assert_error(&mut environment, "The required PIV key was not found. Insert the YubiKey you used to create this profile, then try again.").unwrap();
                environment.application().capture_screenshot("No PIV key on card").unwrap();
                assert!(environment.application().stored_profiles().unwrap().is_empty());
                reader.detach().unwrap();
            }
        }
    }
}
