use crate::scenario_steps::profile_setup::{form, piv};
use crate::scenario_steps::{
    profile_management::public_keys, ssh_authentication::device_certificate,
};
use keyringd_system_tests::{
    application::{SystemTestApplication, features::profile_setup::ProfileSetupWindowDriver},
    environment::SystemTestEnvironment,
};
use keyringd_testkit::{agent::AgentIdentity, evidence_log, evidence_text, scenario};

scenario! {
    group "Profile Recovery / PIV" {
        case "Recover a P-384 PIV CA and authenticate with a new Device Certificate" {
            given "A profile created with P-384 selected in CA signature settings" {
                let (mut environment, reader) = piv::start().unwrap();
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_p384_creation(&mut environment, "p384").unwrap();
                piv::set_initial_pin(&mut environment).unwrap();
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                piv::finish(&mut environment, "P-384 PIV profile").unwrap();
                let source = public_keys::read(&mut environment, "p384").unwrap();
                assert_eq!(AgentIdentity::from_openssh(&source.roaming_key).unwrap().algorithm, "ecdsa-sha2-nistp384");
                evidence_text!("P-384 CA", &source.ca);
            }
            when "Clear the profile store and recover the PIV key" {
                environment.application().reset_profiles().unwrap();
                environment.application().profile_setup_window().open().unwrap();
                piv::submit_recovery(&mut environment, "recovered").unwrap();
                piv::confirm_recovery(&mut environment).unwrap();
                form::create_device_key(&mut environment, false).unwrap();
                piv::enter_pin(&mut environment).unwrap();
                piv::finish(&mut environment, "Recovered P-384 profile").unwrap();
            }
            then "The recovered profile retains the P-384 CA" {
                let saved = environment.application().stored_profiles().unwrap();
                assert_eq!(saved.len(), 1);
                assert_eq!(saved[0]["roamingKey"]["signatureAlgorithm"], "ecdsa-sha2-nistp384");
                assert_eq!(public_keys::copy_ca(&mut environment, "recovered").unwrap(), source.ca);
            }
            when "Remove the card and connect using the recovered Device Certificate" {
                reader.detach().unwrap();
                let (identity, connection) = device_certificate::connect(&mut environment, "recovered", &source.ca).unwrap();
            }
            then "A server trusting the original P-384 CA accepts the certificate" {
                evidence_log!("Device Certificate SSH", &connection.stderr);
                evidence_log!("sshd authentication log", &connection.server_log);
                connection.assert_authenticated(&identity);
            }
        }
    }
}
