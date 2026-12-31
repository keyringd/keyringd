use crate::scenario_steps::profile_setup::{form, piv};
use keyringd_system_tests::{
    application::{SystemTestApplication, features::profile_setup::ProfileSetupWindowDriver},
    environment::SystemTestEnvironment,
};
use keyringd_testkit::scenario;

scenario! {
    group "Profile Setup / PIV" {
        case "Retry key creation after an incorrect PIV PIN" {
            given "A card with a known PIN and one profile" {
                let (mut environment, reader) = piv::start().unwrap();
                piv::enroll(&mut environment, "original").unwrap();
                let original = environment.application().stored_profiles().unwrap();
            }
            when "Enter an incorrect PIN while creating a second key" {
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_creation(&mut environment, "retry").unwrap();
                piv::enter_incorrect_pin(&mut environment).unwrap();
            }
            then "Show two remaining attempts and leave the original profile unchanged" {
                form::assert_error(&mut environment, "Incorrect PIV PIN. 2 attempts remaining.").unwrap();
                environment.application().capture_screenshot("PIV PIN rejected").unwrap();
                assert_eq!(environment.application().stored_profiles().unwrap(), original);
            }
            when "Choose Try again and enter the correct PIN" {
                form::submit(&mut environment).unwrap();
                piv::enter_existing_pin(&mut environment).unwrap();
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                piv::finish(&mut environment, "PIV profile after retry").unwrap();
            }
            then "Exactly one new profile is saved" {
                let saved = environment.application().stored_profiles().unwrap();
                assert_eq!(saved.len(), 2);
                assert!(saved.contains(&original[0]));
                assert!(saved.iter().any(|p| p["displayName"] == "retry" && p["roamingKey"]["type"] == "piv"));
                reader.detach().unwrap();
            }
        }
    }
}
