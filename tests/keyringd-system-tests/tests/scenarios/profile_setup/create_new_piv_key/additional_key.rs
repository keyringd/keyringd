use crate::scenario_steps::profile_management::public_keys;
use crate::scenario_steps::profile_setup::{form, piv};
use keyringd_system_tests::{
    application::{SystemTestApplication, features::profile_setup::ProfileSetupWindowDriver},
    environment::SystemTestEnvironment,
};
use keyringd_testkit::{agent::AgentIdentity, evidence_text, scenario};

scenario! {
    group "Profile Setup / PIV" {
        case "Add a second key with the existing PIN on a configured card" {
            given "An enrolled card with a PIN-protected management key" {
                let (mut environment, reader) = piv::start().unwrap();
                piv::enroll(&mut environment, "original").unwrap();
                let original = public_keys::read(&mut environment, "original").unwrap();
            }
            when "Create another PIV key using the existing PIN" {
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_creation(&mut environment, "additional").unwrap();
                piv::enter_existing_pin(&mut environment).unwrap();
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                piv::finish(&mut environment, "Second PIV profile").unwrap();
            }
            then "The original profile remains intact and the second profile has its own CA" {
                let profiles = environment.application().stored_profiles().unwrap();
                assert_eq!(profiles.len(), 2);
                assert!(profiles.iter().all(|p| p["roamingKey"]["type"] == "piv"));
                let first = public_keys::read(&mut environment, "original").unwrap();
                let second = public_keys::read(&mut environment, "additional").unwrap();
                assert_eq!(first.ca, original.ca);
                assert_ne!(AgentIdentity::from_openssh(&first.roaming_key).unwrap().public_key,
                           AgentIdentity::from_openssh(&second.roaming_key).unwrap().public_key);
                assert_ne!(first.ca, second.ca);
                evidence_text!("Original CA", &first.ca);
                evidence_text!("Additional CA", &second.ca);
                reader.detach().unwrap();
            }
        }
    }
}
