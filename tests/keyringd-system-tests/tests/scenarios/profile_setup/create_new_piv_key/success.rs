use crate::scenario_steps::{
    profile_management::{profile_list, public_keys},
    profile_setup::{completion, form, piv},
    ssh_authentication::device_certificate,
};
use keyringd_system_tests::{
    application::{
        SystemTestApplication,
        features::profile_setup::{
            CompletionPageDriver, ProfileSetupWindowDriver, ProfileSetupWizardDriver,
        },
    },
    environment::SystemTestEnvironment,
};
use keyringd_testkit::{evidence_log, evidence_text, scenario};

scenario! {
    group "Profile Setup / PIV" {
        case "Enroll a factory-state PIV key and authenticate with its Device Certificate" {
            given "A virtual PIV card with factory settings" {
                let (mut environment, reader) = piv::start().unwrap();
            }
            when "Create the Roaming Key and set the initial PIV PIN" {
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_creation(&mut environment, "piv-created").unwrap();
                piv::set_initial_pin(&mut environment).unwrap();
            }
            when "Create the Device Key and approve it with the PIV PIN" {
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                completion::wait_for(&mut environment).unwrap();
                environment.application().capture_screenshot("PIV profile created").unwrap();
                environment.application().profile_setup_window().wizard().unwrap()
                    .completion_page().unwrap().done().unwrap();
            }
            then "The new profile uses a PIV Roaming Key" {
                profile_list::assert_visible(&environment.application().profiles_window().unwrap(), "piv-created").unwrap();
                let stored = environment.application().stored_profiles().unwrap();
                assert_eq!(stored.len(), 1);
                assert_eq!(stored[0]["displayName"], "piv-created");
                assert_eq!(stored[0]["roamingKey"]["type"], "piv");
                let ca = public_keys::copy_ca(&mut environment, "piv-created").unwrap();
                evidence_text!("PIV Certificate Authority", &ca);
            }
            when "Disconnect the reader and connect to a server trusting only the original CA" {
                reader.detach().unwrap();
                let (identity, connection) = device_certificate::connect(
                    &mut environment, "piv-created", &ca,
                ).unwrap();
            }
            then "The Device Certificate authenticates without the reader" {
                evidence_log!("Device Certificate SSH", &connection.stderr);
                evidence_log!("sshd authentication log", &connection.server_log);
                connection.assert_authenticated(&identity);
            }
        }
    }
}
