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
use keyringd_testkit::agent::AgentIdentity;
use keyringd_testkit::{evidence_log, evidence_text, scenario};

scenario! {
    group "Profile Recovery / PIV" {
        case "Recover the original PIV CA with a new Device Key" {
            given "A profile created with a PIV Roaming Key" {
                let (mut environment, reader) = piv::start().unwrap();
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_creation(&mut environment, "piv-created").unwrap();
                piv::set_initial_pin(&mut environment).unwrap();
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                completion::wait_for(&mut environment).unwrap();
                environment.application().capture_screenshot("PIV profile created").unwrap();
                environment.application().profile_setup_window().wizard().unwrap()
                    .completion_page().unwrap().done().unwrap();
                let source = public_keys::read(&mut environment, "piv-created").unwrap();
                let original = environment.application().stored_profiles().unwrap().remove(0);
            }
            when "Start with an empty profile store and select the existing PIV key" {
                environment.application().reset_profiles().unwrap();
                assert!(environment.application().stored_profiles().unwrap().is_empty());
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_recovery(&mut environment, "recovered").unwrap();
                piv::confirm_recovery(&mut environment).unwrap();
            }
            when "Approve the new Device Key with the same PIV PIN" {
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                completion::wait_for(&mut environment).unwrap();
                environment.application().capture_screenshot("Recovered PIV profile").unwrap();
                environment.application().profile_setup_window().wizard().unwrap()
                    .completion_page().unwrap().done().unwrap();
            }
            then "The CA and Roaming Key are unchanged and the Device Key is new" {
                profile_list::assert_visible(&environment.application().profiles_window().unwrap(), "recovered").unwrap();
                let saved = environment.application().stored_profiles().unwrap();
                assert_eq!(saved.len(), 1);
                assert_eq!(saved[0]["displayName"], "recovered");
                assert_eq!(saved[0]["roamingKey"], original["roamingKey"]);
                assert_ne!(saved[0]["deviceKey"], original["deviceKey"]);
                let recovered = public_keys::read(&mut environment, "recovered").unwrap();
                assert_eq!(source.ca, recovered.ca);
                assert_eq!(
                    AgentIdentity::from_openssh(&source.roaming_key).unwrap().public_key,
                    AgentIdentity::from_openssh(&recovered.roaming_key).unwrap().public_key,
                );
                assert_ne!(
                    AgentIdentity::from_openssh(&source.device).unwrap().public_key,
                    AgentIdentity::from_openssh(&recovered.device).unwrap().public_key,
                );
                evidence_text!("Unchanged Certificate Authority", &recovered.ca);
                evidence_text!("PIV public key", &recovered.roaming_key);
                evidence_text!("Source Device Key", &source.device);
                evidence_text!("Recovered Device Key", &recovered.device);
            }
            when "Disconnect the reader and connect to a server trusting only the original CA" {
                reader.detach().unwrap();
                let (identity, connection) = device_certificate::connect(
                    &mut environment, "recovered", &source.ca,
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
